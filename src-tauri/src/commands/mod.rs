use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::application::capture::{
    commit_import_preview as do_commit_import_preview, scan_import_preview, ImportPreviewStore,
};
use crate::application::service::{OrganizerAppService, SafeOpenTarget};
use crate::domain::classification::ExtractedField;
use crate::domain::error::{ErrorCode, SafeErrorResponse};
use crate::domain::models::{
    AppSettings, BatchProgressSnapshot, Category, CommitImportResult, CreateInlineItemRequest,
    DuplicatePolicy, ExportBackupResult, ImportPreview, ItemPreviewPayload, LibraryItem,
    LibraryQueryRequest, LibraryQueryResponse, RestoreLibraryResult, StorageSummary,
    UpdateSettingsRequest,
};
use crate::domain::search::{SearchItemsRequest, SearchResponse};
use crate::domain::validation::validate_item_id;
use crate::infrastructure::backup::BackupLimits;
use crate::infrastructure::extraction::ocr::{
    install_local_tesseract, OcrAvailability, OcrInstallResult,
};
use crate::infrastructure::extraction::ContentExtractor;
use crate::jobs::worker::JobCoordinator;

#[derive(Clone, Default)]
pub struct BackupCancelFlag(pub Arc<AtomicBool>);

pub const EVENT_IMPORT_BATCH_PROGRESS: &str = "import-batch-progress";

async fn run_blocking<T, F>(task: F) -> Result<T, SafeErrorResponse>
where
    T: Send + 'static,
    F: FnOnce() -> crate::domain::error::AppResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|_| SafeErrorResponse {
            code: ErrorCode::InternalError,
            message: "Background task execution failed.".to_string(),
            existing_item_id: None,
        })?
        .map_err(|err| err.to_safe_response())
}

#[tauri::command]
pub async fn get_storage_summary(
    service: State<'_, OrganizerAppService>,
) -> Result<StorageSummary, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.get_storage_summary()).await
}

#[tauri::command]
pub async fn list_categories(
    service: State<'_, OrganizerAppService>,
) -> Result<Vec<Category>, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.list_categories()).await
}

#[tauri::command]
pub async fn list_items(
    service: State<'_, OrganizerAppService>,
    limit: Option<u32>,
) -> Result<Vec<LibraryItem>, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.list_items(limit)).await
}

#[tauri::command]
pub async fn get_item(
    service: State<'_, OrganizerAppService>,
    item_id: String,
) -> Result<Option<LibraryItem>, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.get_item(&item_id)).await
}

#[tauri::command]
pub async fn create_inline_item(
    service: State<'_, OrganizerAppService>,
    request: CreateInlineItemRequest,
) -> Result<LibraryItem, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.create_inline_item(request)).await
}

#[tauri::command]
pub async fn update_item_title(
    service: State<'_, OrganizerAppService>,
    item_id: String,
    display_title: String,
) -> Result<LibraryItem, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.update_item_title(&item_id, &display_title)).await
}

#[tauri::command]
pub async fn update_item_category(
    service: State<'_, OrganizerAppService>,
    item_id: String,
    category_id: String,
) -> Result<LibraryItem, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.update_item_category(&item_id, &category_id)).await
}

#[tauri::command]
pub async fn add_item_tag(
    service: State<'_, OrganizerAppService>,
    item_id: String,
    tag: String,
) -> Result<LibraryItem, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.add_manual_tag(&item_id, &tag)).await
}

#[tauri::command]
pub async fn remove_item_tag(
    service: State<'_, OrganizerAppService>,
    item_id: String,
    tag: String,
) -> Result<LibraryItem, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.remove_tag(&item_id, &tag)).await
}

#[tauri::command]
pub async fn remove_item(
    service: State<'_, OrganizerAppService>,
    item_id: String,
) -> Result<(), SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.remove_item(&item_id)).await
}

#[tauri::command]
pub async fn get_settings(
    service: State<'_, OrganizerAppService>,
) -> Result<AppSettings, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.get_settings()).await
}

#[tauri::command]
pub async fn update_settings(
    service: State<'_, OrganizerAppService>,
    request: UpdateSettingsRequest,
) -> Result<AppSettings, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.update_settings(request)).await
}

/// Opens the native OS multi-file picker, scans selected files safely (skipping symlinks,
/// enforcing limits, checking SHA-256 duplicates), and returns a preview token requiring
/// explicit confirmation before any bytes are copied.
#[tauri::command]
pub async fn pick_and_preview_files(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    preview_store: State<'_, ImportPreviewStore>,
) -> Result<Option<ImportPreview>, SafeErrorResponse> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter(
            "Supported documents & images",
            &["png", "jpg", "jpeg", "pdf", "docx", "txt", "md", "markdown"],
        )
        .pick_files(move |selected| {
            let _ = tx.send(selected);
        });

    let selected = rx.await.map_err(|_| SafeErrorResponse {
        code: ErrorCode::InternalError,
        message: "File selection dialog failed.".to_string(),
        existing_item_id: None,
    })?;

    let Some(file_paths) = selected else {
        return Ok(None);
    };

    let paths: Vec<PathBuf> = file_paths
        .into_iter()
        .filter_map(|fp| fp.into_path().ok())
        .collect();

    if paths.is_empty() {
        return Ok(None);
    }

    let svc = service.inner().clone();
    let store = preview_store.inner().clone();
    run_blocking(move || {
        let pending = scan_import_preview(&svc, &paths, None, "Selected files".to_string())?;
        store.insert(pending).map(Some)
    })
    .await
}

/// Opens the native OS folder picker, scans the chosen directory safely within bounds
/// (skipping symlinks/junctions, enforcing depth/count/size limits), and returns a
/// preview token requiring explicit confirmation before copying.
#[tauri::command]
pub async fn pick_and_preview_folder(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    preview_store: State<'_, ImportPreviewStore>,
) -> Result<Option<ImportPreview>, SafeErrorResponse> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |selected| {
        let _ = tx.send(selected);
    });

    let selected = rx.await.map_err(|_| SafeErrorResponse {
        code: ErrorCode::InternalError,
        message: "Folder selection dialog failed.".to_string(),
        existing_item_id: None,
    })?;

    let Some(folder_fp) = selected else {
        return Ok(None);
    };

    let Ok(folder_path) = folder_fp.into_path() else {
        return Ok(None);
    };

    let folder_label = folder_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("Folder: {s}"))
        .unwrap_or_else(|| "Selected folder".to_string());

    let svc = service.inner().clone();
    let store = preview_store.inner().clone();
    run_blocking(move || {
        let pending = scan_import_preview(
            &svc,
            std::slice::from_ref(&folder_path),
            Some(&folder_path),
            folder_label,
        )?;
        store.insert(pending).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn discard_import_preview(
    preview_store: State<'_, ImportPreviewStore>,
    preview_id: String,
) -> Result<bool, SafeErrorResponse> {
    let clean_id = validate_item_id(&preview_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let store = preview_store.inner().clone();
    run_blocking(move || store.discard(&clean_id)).await
}

#[tauri::command]
pub async fn commit_import_preview(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    preview_store: State<'_, ImportPreviewStore>,
    coordinator: State<'_, JobCoordinator>,
    preview_id: String,
    duplicate_policy: Option<DuplicatePolicy>,
) -> Result<CommitImportResult, SafeErrorResponse> {
    let clean_id = validate_item_id(&preview_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let policy = duplicate_policy.unwrap_or(DuplicatePolicy::Skip);

    let svc = service.inner().clone();
    let store = preview_store.inner().clone();
    let result =
        run_blocking(move || do_commit_import_preview(&svc, &store, &clean_id, policy)).await?;

    if let Some(ref batch) = result.batch {
        let _ = app.emit(EVENT_IMPORT_BATCH_PROGRESS, batch);
        coordinator.wake();
    }

    Ok(result)
}

#[tauri::command]
pub async fn cancel_import_batch(
    coordinator: State<'_, JobCoordinator>,
    batch_id: String,
) -> Result<BatchProgressSnapshot, SafeErrorResponse> {
    let clean_id = validate_item_id(&batch_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let coord = coordinator.inner().clone();
    run_blocking(move || coord.cancel_batch(&clean_id)).await
}

#[tauri::command]
pub async fn retry_import_batch(
    coordinator: State<'_, JobCoordinator>,
    batch_id: String,
) -> Result<BatchProgressSnapshot, SafeErrorResponse> {
    let clean_id = validate_item_id(&batch_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let coord = coordinator.inner().clone();
    run_blocking(move || coord.retry_batch(&clean_id)).await
}

#[tauri::command]
pub async fn get_import_batch(
    service: State<'_, OrganizerAppService>,
    batch_id: String,
) -> Result<Option<BatchProgressSnapshot>, SafeErrorResponse> {
    let clean_id = validate_item_id(&batch_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let svc = service.inner().clone();
    run_blocking(move || svc.get_batch_progress(&clean_id)).await
}

#[tauri::command]
pub async fn list_recent_import_batches(
    service: State<'_, OrganizerAppService>,
    limit: Option<u32>,
) -> Result<Vec<BatchProgressSnapshot>, SafeErrorResponse> {
    let svc = service.inner().clone();
    let cap = limit.unwrap_or(10);
    run_blocking(move || svc.list_recent_batches(cap)).await
}

#[tauri::command]
pub async fn reprocess_item(
    coordinator: State<'_, JobCoordinator>,
    item_id: String,
) -> Result<String, SafeErrorResponse> {
    let clean_id = validate_item_id(&item_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let coord = coordinator.inner().clone();
    run_blocking(move || coord.reprocess_item(&clean_id)).await
}

#[tauri::command]
pub async fn reprocess_incomplete_items(
    coordinator: State<'_, JobCoordinator>,
) -> Result<Option<BatchProgressSnapshot>, SafeErrorResponse> {
    let coord = coordinator.inner().clone();
    run_blocking(move || coord.reprocess_incomplete_items()).await
}

#[tauri::command]
pub async fn get_item_extracted_fields(
    service: State<'_, OrganizerAppService>,
    item_id: String,
) -> Result<Vec<ExtractedField>, SafeErrorResponse> {
    let clean_id = validate_item_id(&item_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let svc = service.inner().clone();
    run_blocking(move || svc.list_item_extracted_fields(&clean_id)).await
}

#[tauri::command]
pub async fn get_ocr_status(
    extractor: State<'_, Arc<ContentExtractor>>,
) -> Result<OcrAvailability, SafeErrorResponse> {
    let ext = extractor.inner().clone();
    run_blocking(move || Ok(ext.ocr_engine().availability())).await
}

#[tauri::command]
pub async fn install_tesseract_ocr(
    extractor: State<'_, Arc<ContentExtractor>>,
) -> Result<OcrInstallResult, SafeErrorResponse> {
    let ext = extractor.inner().clone();
    run_blocking(move || Ok(install_local_tesseract(ext.ocr_engine().as_ref()))).await
}

#[tauri::command]
pub async fn search_items(
    service: State<'_, OrganizerAppService>,
    request: SearchItemsRequest,
) -> Result<SearchResponse, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.search_items(request)).await
}

#[tauri::command]
pub async fn rebuild_search_index(
    service: State<'_, OrganizerAppService>,
) -> Result<u64, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.rebuild_fts_index()).await
}

#[tauri::command]
pub async fn query_library_items(
    service: State<'_, OrganizerAppService>,
    request: LibraryQueryRequest,
) -> Result<LibraryQueryResponse, SafeErrorResponse> {
    let svc = service.inner().clone();
    run_blocking(move || svc.query_library_items(request)).await
}

#[tauri::command]
pub async fn get_item_preview(
    service: State<'_, OrganizerAppService>,
    item_id: String,
) -> Result<ItemPreviewPayload, SafeErrorResponse> {
    let clean_id = validate_item_id(&item_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let svc = service.inner().clone();
    run_blocking(move || svc.get_item_preview(&clean_id)).await
}

/// Opens a strictly validated owned managed file or http(s) URL with the OS default handler
/// only after explicit user confirmation in the UI.
#[tauri::command]
pub async fn open_item_with_os(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    item_id: String,
) -> Result<(), SafeErrorResponse> {
    let clean_id = validate_item_id(&item_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let svc = service.inner().clone();
    let target = run_blocking(move || svc.resolve_safe_open_target(&clean_id)).await?;

    match target {
        SafeOpenTarget::ManagedFile(path) => {
            let path_str = path.to_string_lossy().to_string();
            app.opener()
                .open_path(path_str, None::<&str>)
                .map_err(|_| SafeErrorResponse {
                    code: ErrorCode::StorageIo,
                    message: "Could not open file with the default system application.".to_string(),
                    existing_item_id: None,
                })
        }
        SafeOpenTarget::HttpUrl(url) => {
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|_| SafeErrorResponse {
                    code: ErrorCode::StorageIo,
                    message: "Could not open link in the default browser.".to_string(),
                    existing_item_id: None,
                })
        }
    }
}

/// Exports a single item's managed copy (or note/link text) to a user-selected file path
/// chosen via the native OS Save dialog.
#[tauri::command]
pub async fn export_item_copy(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    item_id: String,
) -> Result<Option<u64>, SafeErrorResponse> {
    let clean_id = validate_item_id(&item_id)
        .map_err(|e| e.to_safe_response())?
        .to_string();
    let svc = service.inner().clone();
    let id_for_lookup = clean_id.clone();
    let item = run_blocking(move || svc.get_item(&id_for_lookup))
        .await?
        .ok_or_else(|| SafeErrorResponse {
            code: ErrorCode::NotFound,
            message: "Requested item was not found.".to_string(),
            existing_item_id: None,
        })?;

    let default_name: String = if item.managed_relpath.is_some() {
        item.original_name
            .chars()
            .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
            .take(120)
            .collect()
    } else {
        let stem: String = item
            .display_title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(60)
            .collect();
        format!("{stem}.txt")
    };

    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_file_name(default_name)
        .save_file(move |selected| {
            let _ = tx.send(selected);
        });

    let selected = rx.await.map_err(|_| SafeErrorResponse {
        code: ErrorCode::InternalError,
        message: "Export dialog failed.".to_string(),
        existing_item_id: None,
    })?;

    let Some(file_path) = selected else {
        return Ok(None);
    };
    let Ok(dest_path) = file_path.into_path() else {
        return Ok(None);
    };

    let svc2 = service.inner().clone();
    let bytes = run_blocking(move || svc2.export_item_copy_to_path(&clean_id, &dest_path)).await?;
    Ok(Some(bytes))
}

#[tauri::command]
pub async fn export_portable_backup(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    cancel_flag: State<'_, BackupCancelFlag>,
) -> Result<Option<ExportBackupResult>, SafeErrorResponse> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Portable Backup ZIP", &["zip"])
        .set_file_name("saan-backup-v1.zip")
        .save_file(move |selected| {
            let _ = tx.send(selected);
        });

    let selected = rx.await.map_err(|_| SafeErrorResponse {
        code: ErrorCode::InternalError,
        message: "Backup destination dialog failed.".to_string(),
        existing_item_id: None,
    })?;

    let Some(fp) = selected else {
        return Ok(None);
    };
    let Ok(dest_zip) = fp.into_path() else {
        return Ok(None);
    };

    cancel_flag.0.store(false, Ordering::SeqCst);
    let flag = cancel_flag.0.clone();
    let svc = service.inner().clone();
    let res = run_blocking(move || svc.export_portable_backup(&dest_zip, &flag)).await?;
    Ok(Some(res))
}

#[tauri::command]
pub async fn restore_portable_backup(
    app: AppHandle,
    service: State<'_, OrganizerAppService>,
    cancel_flag: State<'_, BackupCancelFlag>,
) -> Result<Option<RestoreLibraryResult>, SafeErrorResponse> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Portable Backup ZIP", &["zip"])
        .pick_file(move |selected| {
            let _ = tx.send(selected);
        });

    let selected = rx.await.map_err(|_| SafeErrorResponse {
        code: ErrorCode::InternalError,
        message: "Backup file picker dialog failed.".to_string(),
        existing_item_id: None,
    })?;

    let Some(fp) = selected else {
        return Ok(None);
    };
    let Ok(zip_path) = fp.into_path() else {
        return Ok(None);
    };

    let restored_parent = app
        .path()
        .app_local_data_dir()
        .map_err(|_| SafeErrorResponse {
            code: ErrorCode::StorageIo,
            message: "Could not resolve app local data directory.".to_string(),
            existing_item_id: None,
        })?
        .join("restored_libraries");

    cancel_flag.0.store(false, Ordering::SeqCst);
    let flag = cancel_flag.0.clone();
    let svc = service.inner().clone();
    let (_, result) = run_blocking(move || {
        svc.restore_portable_backup(&zip_path, &restored_parent, &BackupLimits::default(), &flag)
    })
    .await?;
    Ok(Some(result))
}

#[tauri::command]
pub async fn cancel_active_backup(
    cancel_flag: State<'_, BackupCancelFlag>,
) -> Result<(), SafeErrorResponse> {
    cancel_flag.0.store(true, Ordering::SeqCst);
    Ok(())
}
