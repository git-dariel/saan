pub mod application;
pub mod commands;
pub mod domain;
pub mod infrastructure;
pub mod jobs;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use crate::application::capture::ImportPreviewStore;
use crate::application::service::OrganizerAppService;
use crate::commands::{BackupCancelFlag, EVENT_IMPORT_BATCH_PROGRESS};
use crate::domain::models::BatchProgressSnapshot;
use crate::infrastructure::extraction::ocr::{PdftoppmRasterizer, TesseractCliOcr};
use crate::infrastructure::extraction::{ContentExtractor, ExtractionLimits};
use crate::jobs::worker::{
    resolve_worker_concurrency, ExtractionPipelineProcessor, JobCoordinator, ProgressSink,
};

struct TauriProgressSink {
    app_handle: AppHandle,
}

impl ProgressSink for TauriProgressSink {
    fn emit_batch_progress(&self, snapshot: &BatchProgressSnapshot) {
        let _ = self.app_handle.emit(EVENT_IMPORT_BATCH_PROGRESS, snapshot);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app.path().app_local_data_dir()?;
            let library_root = app_data_dir.join("library");
            let service = OrganizerAppService::open_at(library_root)
                .map_err(|err| std::io::Error::other(err.to_safe_response().message))?;
            let recovery = service.run_startup_recovery();

            // Discover bundled sidecar/resource paths first (if packaged), falling back
            // to local system Tesseract / tessdata discovery with zero network calls.
            let resource_dir = app.path().resource_dir().ok();
            let bundled_tesseract = resource_dir.as_ref().map(|d| {
                d.join("binaries")
                    .join("tesseract-x86_64-pc-windows-msvc.exe")
            });
            let bundled_tessdata = resource_dir
                .as_ref()
                .map(|d| d.join("resources").join("tessdata"));
            let bundled_pdftoppm = resource_dir.as_ref().map(|d| {
                d.join("binaries")
                    .join("pdftoppm-x86_64-pc-windows-msvc.exe")
            });

            let ocr_engine = Arc::new(TesseractCliOcr::new(bundled_tesseract, bundled_tessdata));
            let rasterizer = Arc::new(PdftoppmRasterizer::new(bundled_pdftoppm));
            let extractor = Arc::new(ContentExtractor::new(
                ocr_engine,
                rasterizer,
                ExtractionLimits::default(),
            ));

            let sink = Arc::new(TauriProgressSink {
                app_handle: app.handle().clone(),
            });
            let processor = Arc::new(ExtractionPipelineProcessor::new(
                service.clone(),
                extractor.clone(),
            ));
            let initial_concurrency = service
                .get_settings()
                .map(|s| resolve_worker_concurrency(s.concurrency_profile))
                .ok();
            let coordinator =
                JobCoordinator::new(service.clone(), processor, sink, initial_concurrency);

            let rt_handle = tauri::async_runtime::handle();
            coordinator.start(rt_handle.inner());
            if recovery
                .map(|r| r.interrupted_jobs_reset > 0)
                .unwrap_or(false)
            {
                coordinator.wake();
            }

            app.manage(service);
            app.manage(extractor);
            app.manage(ImportPreviewStore::default());
            app.manage(BackupCancelFlag::default());
            app.manage(coordinator);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_storage_summary,
            commands::list_categories,
            commands::list_items,
            commands::get_item,
            commands::create_inline_item,
            commands::update_item_title,
            commands::update_item_category,
            commands::add_item_tag,
            commands::remove_item_tag,
            commands::remove_item,
            commands::get_settings,
            commands::update_settings,
            commands::pick_and_preview_files,
            commands::pick_and_preview_folder,
            commands::discard_import_preview,
            commands::commit_import_preview,
            commands::cancel_import_batch,
            commands::retry_import_batch,
            commands::get_import_batch,
            commands::list_recent_import_batches,
            commands::reprocess_item,
            commands::reprocess_incomplete_items,
            commands::get_item_extracted_fields,
            commands::get_ocr_status,
            commands::install_tesseract_ocr,
            commands::search_items,
            commands::rebuild_search_index,
            commands::query_library_items,
            commands::get_item_preview,
            commands::open_item_with_os,
            commands::export_item_copy,
            commands::export_portable_backup,
            commands::restore_portable_backup,
            commands::cancel_active_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Saan");
}

#[cfg(test)]
mod tests {
    #[test]
    fn starter_config_is_valid_json_with_restrictive_csp() {
        let raw = include_str!("../tauri.conf.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("tauri.conf.json must be valid JSON");

        let csp = parsed["app"]["security"]["csp"]
            .as_str()
            .expect("CSP must be configured");
        assert!(csp.contains("default-src 'self'"));
        assert!(csp.contains("object-src 'none'"));
        assert!(!csp.contains("https://"));
        assert!(!csp.contains("unsafe-eval"));
    }

    #[test]
    fn default_capability_is_narrow_and_main_window_only() {
        let raw = include_str!("../capabilities/default.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("default capability must be valid JSON");

        assert_eq!(parsed["windows"], serde_json::json!(["main"]));
        assert_eq!(parsed["permissions"], serde_json::json!(["core:default"]));
    }
}
