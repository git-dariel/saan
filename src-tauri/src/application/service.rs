use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use uuid::Uuid;

use crate::domain::classification::{classify_and_extract, ExtractedField};
use crate::domain::error::{AppError, AppResult};
use crate::domain::models::{
    AppSettings, BatchProgressSnapshot, Category, ClaimedJob, CreateInlineItemRequest,
    ExportBackupResult, ItemKind, ItemPreviewPayload, ItemStatus, LibraryItem, LibraryQueryRequest,
    LibraryQueryResponse, NewManagedFileItem, RestoreLibraryResult, StartupRecoveryReport,
    StorageSummary, SystemExtractionUpdate, TagOrigin, UpdateSettingsRequest,
};
use crate::domain::search::{SearchItemsRequest, SearchResponse};
use crate::domain::validation::{
    normalize_tag, validate_category_id, validate_display_title, validate_import_limit_mb,
    validate_inline_content, validate_item_id,
};
use crate::infrastructure::backup::{self, BackupLimits};
use crate::infrastructure::db::Database;
use crate::infrastructure::repositories;
use crate::infrastructure::search_engine;
use crate::infrastructure::storage::ManagedStorage;

/// Thread-safe application service coordinating SQLite metadata and app-owned file storage.
/// Independent of Tauri so it can be thoroughly tested in Rust unit/integration tests.
#[derive(Clone)]
pub struct OrganizerAppService {
    db: Arc<Mutex<Database>>,
    storage: ManagedStorage,
}

impl OrganizerAppService {
    pub fn open_at(root_dir: PathBuf) -> AppResult<Self> {
        let storage = ManagedStorage::new(root_dir)?;
        let db = Database::open(&storage.db_path())?;
        Ok(Self {
            db: Arc::new(Mutex::new(db)),
            storage,
        })
    }

    pub fn storage(&self) -> &ManagedStorage {
        &self.storage
    }

    fn lock_db(&self) -> AppResult<std::sync::MutexGuard<'_, Database>> {
        self.db
            .lock()
            .map_err(|_| AppError::Internal("Database mutex poisoned".to_string()))
    }

    /// Reconciles leftover staging files, orphan managed files, and interrupted jobs on startup.
    pub fn run_startup_recovery(&self) -> AppResult<StartupRecoveryReport> {
        let mut db = self.lock_db()?;
        let interrupted_jobs_reset = repositories::reset_interrupted_jobs(&mut db)?;
        let known_relpaths = repositories::list_all_managed_relpaths(&db)?;
        let (staging_files_cleaned, orphan_managed_files_removed) =
            self.storage.reconcile_startup(&known_relpaths)?;

        Ok(StartupRecoveryReport {
            staging_files_cleaned,
            orphan_managed_files_removed,
            interrupted_jobs_reset,
        })
    }

    pub fn get_storage_summary(&self) -> AppResult<StorageSummary> {
        let db = self.lock_db()?;
        repositories::get_storage_summary(&db)
    }

    pub fn list_categories(&self) -> AppResult<Vec<Category>> {
        let db = self.lock_db()?;
        repositories::list_categories(&db)
    }

    pub fn list_items(&self, limit: Option<u32>) -> AppResult<Vec<LibraryItem>> {
        let db = self.lock_db()?;
        repositories::list_items(&db, limit)
    }

    pub fn query_library_items(&self, req: LibraryQueryRequest) -> AppResult<LibraryQueryResponse> {
        let db = self.lock_db()?;
        repositories::query_library_items(&db, &req)
    }

    pub fn get_item(&self, item_id: &str) -> AppResult<Option<LibraryItem>> {
        let clean_id = validate_item_id(item_id)?;
        let db = self.lock_db()?;
        repositories::get_item(&db, clean_id)
    }

    pub fn create_inline_item(&self, req: CreateInlineItemRequest) -> AppResult<LibraryItem> {
        let content = validate_inline_content(req.kind, &req.content)?;

        let title = match req.title {
            Some(ref t) if !t.trim().is_empty() => validate_display_title(t)?,
            _ => {
                let derived = content
                    .lines()
                    .next()
                    .unwrap_or("Untitled")
                    .chars()
                    .take(80)
                    .collect::<String>();
                validate_display_title(&derived)?
            }
        };

        let (original_name, mime_type, source_label): (&str, &str, &str) = match req.kind {
            ItemKind::Url => ("Saved link", "text/uri-list", "Pasted URL (text only)"),
            ItemKind::Note => ("Quick note", "text/plain", "Pasted note"),
            _ => {
                return Err(AppError::Validation(
                    "Only note or url kinds can be created inline.".to_string(),
                ));
            }
        };

        let classification = classify_and_extract(req.kind, &title, original_name, &content);
        let mut initial_tags: Vec<String> = classification.suggested_tags;
        let default_tag = if req.kind == ItemKind::Url {
            "link"
        } else {
            "note"
        };
        if !initial_tags.iter().any(|t| t == default_tag) {
            initial_tags.push(default_tag.to_string());
        }
        let tag_refs: Vec<&str> = initial_tags.iter().map(String::as_str).collect();

        let id = Uuid::new_v4().to_string();
        let mut db = self.lock_db()?;
        let item = repositories::insert_inline_item(
            &mut db,
            &id,
            &title,
            original_name,
            req.kind,
            mime_type,
            content.len() as u64,
            Some(source_label),
            &classification.category_id,
            &content,
            &tag_refs,
        )?;
        if !classification.extracted_fields.is_empty() {
            repositories::save_extracted_fields(&mut db, &id, &classification.extracted_fields)?;
        }
        Ok(item)
    }

    /// Safely copies an explicitly selected file into app-owned managed storage and
    /// persists its metadata record. Originals remain untouched. If duplicate SHA-256
    /// is detected or DB persistence fails, the newly staged copy is cleaned up.
    pub fn import_managed_file(
        &self,
        source_path: &Path,
        allowed_root: Option<&Path>,
        kind: ItemKind,
        mime_type: &str,
        source_label: Option<String>,
    ) -> AppResult<LibraryItem> {
        if matches!(kind, ItemKind::Note | ItemKind::Url) {
            return Err(AppError::Validation(
                "File import requires a file item kind.".to_string(),
            ));
        }

        let max_bytes = {
            let db = self.lock_db()?;
            let settings = repositories::get_settings(&db)?;
            u64::from(settings.max_import_file_mb) * 1024 * 1024
        };

        let original_name = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.trim().is_empty())
            .ok_or_else(|| {
                AppError::Validation("Source file has an invalid filename.".to_string())
            })?
            .to_string();

        let derived_title = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&original_name)
            .chars()
            .take(200)
            .collect::<String>();
        let display_title = validate_display_title(&derived_title)?;

        let staged = self
            .storage
            .stage_and_commit_file(source_path, allowed_root, max_bytes)?;

        let record = NewManagedFileItem {
            id: Uuid::new_v4().to_string(),
            display_title,
            original_name,
            kind,
            mime_type: mime_type.trim().to_string(),
            managed_relpath: staged.managed_relpath.clone(),
            size_bytes: staged.size_bytes,
            sha256: staged.sha256,
            source_label,
            original_modified_at: None,
            category_id: "uncategorized".to_string(),
            status: ItemStatus::Queued,
        };

        let mut db = self.lock_db()?;
        match repositories::insert_managed_file_item(&mut db, &record) {
            Ok(item) => Ok(item),
            Err(err) => {
                // Roll back the managed file copy so no orphan file remains.
                let _ = self.storage.remove_managed_file(&staged.managed_relpath);
                Err(err)
            }
        }
    }

    pub fn update_item_title(&self, item_id: &str, new_title: &str) -> AppResult<LibraryItem> {
        let clean_id = validate_item_id(item_id)?;
        let clean_title = validate_display_title(new_title)?;
        let mut db = self.lock_db()?;
        repositories::update_user_title(&mut db, clean_id, &clean_title)
    }

    pub fn update_item_category(&self, item_id: &str, category_id: &str) -> AppResult<LibraryItem> {
        let clean_id = validate_item_id(item_id)?;
        let clean_cat = validate_category_id(category_id)?;
        let mut db = self.lock_db()?;
        repositories::update_user_category(&mut db, clean_id, clean_cat)
    }

    pub fn apply_system_extraction(
        &self,
        update: SystemExtractionUpdate,
    ) -> AppResult<LibraryItem> {
        validate_item_id(&update.item_id)?;
        let mut db = self.lock_db()?;
        repositories::apply_system_extraction_update(&mut db, &update)
    }

    pub fn add_manual_tag(&self, item_id: &str, raw_tag: &str) -> AppResult<LibraryItem> {
        let clean_id = validate_item_id(item_id)?;
        let _ = normalize_tag(raw_tag)?;
        let mut db = self.lock_db()?;
        repositories::add_item_tag(&mut db, clean_id, raw_tag, TagOrigin::Manual)
    }

    pub fn remove_tag(&self, item_id: &str, raw_tag: &str) -> AppResult<LibraryItem> {
        let clean_id = validate_item_id(item_id)?;
        let _ = normalize_tag(raw_tag)?;
        let mut db = self.lock_db()?;
        repositories::remove_item_tag(&mut db, clean_id, raw_tag)
    }

    /// Removes the item from SQLite and FTS5, then safely removes only its app-owned
    /// managed copy (never touches external source files).
    pub fn remove_item(&self, item_id: &str) -> AppResult<()> {
        let clean_id = validate_item_id(item_id)?;
        let managed_relpath = {
            let mut db = self.lock_db()?;
            repositories::delete_item(&mut db, clean_id)?
        };
        if let Some(relpath) = managed_relpath {
            let _ = self.storage.remove_managed_file(&relpath)?;
        }
        self.storage.remove_preview_cache(clean_id);
        Ok(())
    }

    /// Returns a safe, bounded preview payload for an item (EXIF-stripped PNG data URL
    /// for images, bounded plain text for notes/links/text, document metadata for PDF/DOCX).
    pub fn get_item_preview(&self, item_id: &str) -> AppResult<ItemPreviewPayload> {
        let clean_id = validate_item_id(item_id)?;
        let item = {
            let db = self.lock_db()?;
            repositories::get_item(&db, clean_id)?
        }
        .ok_or_else(|| AppError::NotFound("item".to_string()))?;

        match item.kind {
            ItemKind::Image => {
                let relpath = item
                    .managed_relpath
                    .as_deref()
                    .ok_or_else(|| AppError::NotFound("managed file".to_string()))?;
                let png_bytes = self
                    .storage
                    .get_or_generate_image_preview(&item.id, relpath)?;
                let encoded = BASE64_STANDARD.encode(&png_bytes);
                Ok(ItemPreviewPayload {
                    preview_kind: "image".to_string(),
                    mime_type: "image/png".to_string(),
                    data_url: Some(format!("data:image/png;base64,{encoded}")),
                    text_excerpt: None,
                    truncated: false,
                })
            }
            ItemKind::Text | ItemKind::Note | ItemKind::Url => {
                const MAX_PREVIEW_BYTES: usize = 64 * 1024;
                let truncated = item.extracted_text.len() > MAX_PREVIEW_BYTES;
                let excerpt = if truncated {
                    let mut end = MAX_PREVIEW_BYTES;
                    while end > 0 && !item.extracted_text.is_char_boundary(end) {
                        end -= 1;
                    }
                    item.extracted_text[..end].to_string()
                } else {
                    item.extracted_text.clone()
                };
                Ok(ItemPreviewPayload {
                    preview_kind: "text".to_string(),
                    mime_type: item.mime_type,
                    data_url: None,
                    text_excerpt: Some(excerpt),
                    truncated,
                })
            }
            ItemKind::Pdf | ItemKind::Docx => Ok(ItemPreviewPayload {
                preview_kind: "document".to_string(),
                mime_type: item.mime_type,
                data_url: None,
                text_excerpt: None,
                truncated: false,
            }),
        }
    }

    pub fn export_item_copy_to_path(&self, item_id: &str, dest_path: &Path) -> AppResult<u64> {
        let clean_id = validate_item_id(item_id)?;
        let item = {
            let db = self.lock_db()?;
            repositories::get_item(&db, clean_id)?
        }
        .ok_or_else(|| AppError::NotFound("item".to_string()))?;

        if let Some(relpath) = item.managed_relpath.as_deref() {
            self.storage.export_managed_copy(relpath, dest_path)
        } else {
            self.storage
                .export_inline_bytes(item.extracted_text.as_bytes(), dest_path)
        }
    }

    /// Resolves a strictly validated safe open target for explicit user confirmation.
    /// Rejects non-HTTP(S) URL schemes and any unsupported/executable file extensions.
    pub fn resolve_safe_open_target(&self, item_id: &str) -> AppResult<SafeOpenTarget> {
        let clean_id = validate_item_id(item_id)?;
        let item = {
            let db = self.lock_db()?;
            repositories::get_item(&db, clean_id)?
        }
        .ok_or_else(|| AppError::NotFound("item".to_string()))?;

        if item.kind == ItemKind::Url {
            let url = item
                .extracted_text
                .split_whitespace()
                .find(|tok| tok.starts_with("https://") || tok.starts_with("http://"))
                .map(|tok| tok.trim_end_matches(['.', ',', ';', ')', ']']).to_string())
                .ok_or_else(|| {
                    AppError::Validation(
                        "Saved link does not contain a valid http:// or https:// URL.".to_string(),
                    )
                })?;
            return Ok(SafeOpenTarget::HttpUrl(url));
        }

        let relpath = item.managed_relpath.as_deref().ok_or_else(|| {
            AppError::Validation("This item does not have an external file to open.".to_string())
        })?;
        let canonical = self.storage.resolve_managed_path(relpath)?;
        let ext = canonical
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "pdf" | "docx" | "txt" | "md" | "markdown"
        ) {
            return Err(AppError::PathSecurity(
                "Refusing to open unsupported or executable file type.".to_string(),
            ));
        }
        Ok(SafeOpenTarget::ManagedFile(canonical))
    }

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let db = self.lock_db()?;
        repositories::get_settings(&db)
    }

    pub fn update_settings(&self, req: UpdateSettingsRequest) -> AppResult<AppSettings> {
        let mut db = self.lock_db()?;
        let mut current = repositories::get_settings(&db)?;

        if let Some(theme) = req.theme {
            current.theme = theme;
        }
        if let Some(lang) = req.ocr_language {
            current.ocr_language = lang;
        }
        if let Some(limit_mb) = req.max_import_file_mb {
            current.max_import_file_mb = validate_import_limit_mb(limit_mb)?;
        }
        if let Some(done) = req.onboarding_completed {
            current.onboarding_completed = done;
        }
        if let Some(profile) = req.concurrency_profile {
            current.concurrency_profile = profile;
        }

        repositories::save_settings(&mut db, &current)?;
        Ok(current)
    }

    pub fn rebuild_fts_index(&self) -> AppResult<u64> {
        let mut db = self.lock_db()?;
        db.rebuild_fts_index()
    }

    pub fn find_item_id_by_sha256(&self, sha256: &str) -> AppResult<Option<String>> {
        let db = self.lock_db()?;
        repositories::find_item_id_by_sha256(&db, sha256)
    }

    pub fn create_import_batch(&self, batch_id: &str, total_items: u64) -> AppResult<()> {
        let mut db = self.lock_db()?;
        repositories::create_import_batch(&mut db, batch_id, total_items)
    }

    pub fn insert_managed_file_with_job(
        &self,
        record: &NewManagedFileItem,
        batch_id: &str,
        job_id: &str,
    ) -> AppResult<LibraryItem> {
        let mut db = self.lock_db()?;
        repositories::insert_managed_file_item_with_job(&mut db, record, batch_id, job_id)
    }

    pub fn claim_next_queued_job(&self) -> AppResult<Option<ClaimedJob>> {
        let mut db = self.lock_db()?;
        repositories::claim_next_queued_job(&mut db)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish_job(
        &self,
        job_id: &str,
        item_id: &str,
        final_state: ItemStatus,
        status_note: Option<&str>,
        safe_error_code: Option<&str>,
        extracted_text: Option<&str>,
        extraction_version: Option<i64>,
        suggested_category_id: Option<&str>,
        rule_tags: Option<&[String]>,
        extracted_fields: Option<&[ExtractedField]>,
    ) -> AppResult<()> {
        let mut db = self.lock_db()?;
        repositories::finish_job(
            &mut db,
            job_id,
            item_id,
            final_state,
            status_note,
            safe_error_code,
            extracted_text,
            extraction_version,
            suggested_category_id,
            rule_tags,
            extracted_fields,
        )
    }

    pub fn list_item_extracted_fields(&self, item_id: &str) -> AppResult<Vec<ExtractedField>> {
        let clean_id = validate_item_id(item_id)?;
        let db = self.lock_db()?;
        repositories::list_item_extracted_fields(&db, clean_id)
    }

    pub fn enqueue_reprocess_job(&self, item_id: &str) -> AppResult<String> {
        let clean_id = validate_item_id(item_id)?;
        let job_id = Uuid::new_v4().to_string();
        let mut db = self.lock_db()?;
        repositories::enqueue_reprocess_job(&mut db, clean_id, &job_id)?;
        Ok(job_id)
    }

    pub fn enqueue_reprocess_incomplete_items(&self) -> AppResult<Option<BatchProgressSnapshot>> {
        let batch_id = Uuid::new_v4().to_string();
        let mut db = self.lock_db()?;
        repositories::enqueue_reprocess_incomplete_items(&mut db, &batch_id)
    }

    pub fn search_items(&self, request: SearchItemsRequest) -> AppResult<SearchResponse> {
        let db = self.lock_db()?;
        search_engine::execute_search(&db, &request)
    }

    pub fn seed_synthetic_benchmark_records(&self, count: u32) -> AppResult<u32> {
        let mut db = self.lock_db()?;
        search_engine::seed_synthetic_benchmark_records(&mut db, count)
    }

    pub fn is_batch_cancelled(&self, batch_id: &str) -> AppResult<bool> {
        let db = self.lock_db()?;
        repositories::is_batch_cancelled(&db, batch_id)
    }

    pub fn cancel_batch_jobs(&self, batch_id: &str) -> AppResult<BatchProgressSnapshot> {
        let clean_id = validate_item_id(batch_id)?;
        let mut db = self.lock_db()?;
        repositories::cancel_batch_jobs(&mut db, clean_id)
    }

    pub fn retry_batch_jobs(&self, batch_id: &str) -> AppResult<(BatchProgressSnapshot, u64)> {
        let clean_id = validate_item_id(batch_id)?;
        let mut db = self.lock_db()?;
        repositories::retry_batch_jobs(&mut db, clean_id)
    }

    pub fn get_batch_progress(&self, batch_id: &str) -> AppResult<Option<BatchProgressSnapshot>> {
        let clean_id = validate_item_id(batch_id)?;
        let db = self.lock_db()?;
        repositories::get_batch_progress(&db, clean_id)
    }

    pub fn list_recent_batches(&self, limit: u32) -> AppResult<Vec<BatchProgressSnapshot>> {
        let db = self.lock_db()?;
        repositories::list_recent_batches(&db, limit)
    }

    pub fn export_portable_backup(
        &self,
        dest_zip: &Path,
        cancelled: &AtomicBool,
    ) -> AppResult<ExportBackupResult> {
        let db = self.lock_db()?;
        backup::export_library_to_zip(&db, &self.storage, dest_zip, cancelled)
    }

    pub fn restore_portable_backup(
        &self,
        zip_path: &Path,
        target_parent_dir: &Path,
        limits: &BackupLimits,
        cancelled: &AtomicBool,
    ) -> AppResult<(PathBuf, RestoreLibraryResult)> {
        backup::restore_backup_to_new_library(zip_path, target_parent_dir, limits, cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafeOpenTarget {
    ManagedFile(PathBuf),
    HttpUrl(String),
}
