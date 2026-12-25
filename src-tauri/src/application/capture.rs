use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::application::service::OrganizerAppService;
use crate::domain::error::{AppError, AppResult};
use crate::domain::models::{
    CommitImportFailure, CommitImportResult, DuplicatePolicy, ExclusionReason, ImportExclusion,
    ImportPreview, ImportPreviewFile, ItemKind, ItemStatus, NewManagedFileItem,
};
use crate::domain::validation::{sanitize_extension, validate_display_title};

pub const MAX_SCAN_FILES: usize = 500;
pub const MAX_SCAN_DEPTH: usize = 10;
const MAX_PENDING_PREVIEWS: usize = 16;
const HASH_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct PendingPreviewCandidate {
    pub canonical_path: PathBuf,
    pub display_name: String,
    pub kind: ItemKind,
    pub mime_type: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub is_duplicate: bool,
    pub existing_item_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PendingImportPreview {
    pub preview_id: String,
    pub source_label: String,
    pub allowed_root: Option<PathBuf>,
    pub candidates: Vec<PendingPreviewCandidate>,
    pub exclusions: Vec<ImportExclusion>,
}

/// Short-lived in-memory store holding explicitly user-selected import previews.
/// Ensures the renderer only sends an opaque `preview_id` to commit an import
/// rather than arbitrary host filesystem paths.
#[derive(Clone, Default)]
pub struct ImportPreviewStore {
    inner: Arc<Mutex<HashMap<String, PendingImportPreview>>>,
}

impl ImportPreviewStore {
    pub fn insert(&self, pending: PendingImportPreview) -> AppResult<ImportPreview> {
        let preview = build_public_preview(&pending);
        let mut map = self
            .inner
            .lock()
            .map_err(|_| AppError::Internal("Preview store mutex poisoned".to_string()))?;
        if map.len() >= MAX_PENDING_PREVIEWS {
            if let Some(oldest_key) = map.keys().next().cloned() {
                map.remove(&oldest_key);
            }
        }
        map.insert(pending.preview_id.clone(), pending);
        Ok(preview)
    }

    pub fn take(&self, preview_id: &str) -> AppResult<PendingImportPreview> {
        let mut map = self
            .inner
            .lock()
            .map_err(|_| AppError::Internal("Preview store mutex poisoned".to_string()))?;
        map.remove(preview_id)
            .ok_or_else(|| AppError::NotFound("import preview".to_string()))
    }

    pub fn discard(&self, preview_id: &str) -> AppResult<bool> {
        let mut map = self
            .inner
            .lock()
            .map_err(|_| AppError::Internal("Preview store mutex poisoned".to_string()))?;
        Ok(map.remove(preview_id).is_some())
    }
}

fn build_public_preview(pending: &PendingImportPreview) -> ImportPreview {
    let mut supported_files = Vec::with_capacity(pending.candidates.len());
    let mut total_supported_bytes = 0u64;
    let mut duplicate_count = 0u64;

    for cand in &pending.candidates {
        total_supported_bytes = total_supported_bytes.saturating_add(cand.size_bytes);
        if cand.is_duplicate {
            duplicate_count += 1;
        }
        supported_files.push(ImportPreviewFile {
            display_name: cand.display_name.clone(),
            kind: cand.kind,
            mime_type: cand.mime_type.clone(),
            size_bytes: cand.size_bytes,
            is_duplicate: cand.is_duplicate,
            existing_item_id: cand.existing_item_id.clone(),
        });
    }

    ImportPreview {
        preview_id: pending.preview_id.clone(),
        source_label: pending.source_label.clone(),
        total_supported_count: supported_files.len() as u64,
        total_supported_bytes,
        duplicate_count,
        excluded_count: pending.exclusions.len() as u64,
        supported_files,
        exclusions: pending.exclusions.clone(),
    }
}

pub fn classify_extension(ext: Option<&str>) -> Option<(ItemKind, &'static str)> {
    let clean = sanitize_extension(ext)?;
    match clean.as_str() {
        "png" => Some((ItemKind::Image, "image/png")),
        "jpg" | "jpeg" => Some((ItemKind::Image, "image/jpeg")),
        "pdf" => Some((ItemKind::Pdf, "application/pdf")),
        "docx" => Some((
            ItemKind::Docx,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        )),
        "txt" => Some((ItemKind::Text, "text/plain")),
        "md" | "markdown" => Some((ItemKind::Text, "text/markdown")),
        _ => None,
    }
}

fn safe_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("unnamed-file")
        .to_string()
}

fn hash_file_streaming(path: &Path, max_bytes: u64) -> AppResult<(u64, String)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; HASH_CHUNK_BYTES];
    let mut total = 0u64;

    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total = total
            .checked_add(n as u64)
            .ok_or_else(|| AppError::LimitExceeded("File size overflow.".to_string()))?;
        if total > max_bytes {
            return Err(AppError::LimitExceeded(format!(
                "File exceeds maximum allowed size ({max_bytes} bytes)."
            )));
        }
        hasher.update(&buf[..n]);
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok((total, hex))
}

/// Scans explicitly selected files or a folder, skipping symlinks/junctions,
/// enforcing root/depth/count/size limits, and flagging exact SHA-256 duplicates.
pub fn scan_import_preview(
    service: &OrganizerAppService,
    selected_paths: &[PathBuf],
    allowed_root: Option<&Path>,
    source_label: String,
) -> AppResult<PendingImportPreview> {
    let settings = service.get_settings()?;
    let max_file_bytes = u64::from(settings.max_import_file_mb) * 1024 * 1024;

    let canonical_root = match allowed_root {
        Some(root) => {
            let meta = fs::symlink_metadata(root)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(AppError::PathSecurity(
                    "Selected folder is not a valid non-symlink directory.".to_string(),
                ));
            }
            Some(fs::canonicalize(root)?)
        }
        None => None,
    };

    let mut candidates = Vec::new();
    let mut exclusions = Vec::new();
    let mut seen_hashes_in_batch: HashMap<String, String> = HashMap::new();
    let mut scanned_count = 0usize;

    let mut queue: Vec<(PathBuf, usize)> = selected_paths.iter().cloned().map(|p| (p, 0)).collect();

    while let Some((path, depth)) = queue.pop() {
        if scanned_count >= MAX_SCAN_FILES {
            exclusions.push(ImportExclusion {
                display_name: safe_display_name(&path),
                reason: ExclusionReason::ScanLimitReached,
            });
            continue;
        }

        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => {
                exclusions.push(ImportExclusion {
                    display_name: safe_display_name(&path),
                    reason: ExclusionReason::UnreadableOrMissing,
                });
                continue;
            }
        };

        if meta.file_type().is_symlink() {
            exclusions.push(ImportExclusion {
                display_name: safe_display_name(&path),
                reason: ExclusionReason::SymlinkSkipped,
            });
            continue;
        }

        if meta.is_dir() {
            if depth >= MAX_SCAN_DEPTH {
                exclusions.push(ImportExclusion {
                    display_name: safe_display_name(&path),
                    reason: ExclusionReason::ScanLimitReached,
                });
                continue;
            }
            match fs::read_dir(&path) {
                Ok(entries) => {
                    let mut children = Vec::new();
                    for entry in entries.flatten() {
                        children.push(entry.path());
                    }
                    children.sort();
                    for child in children.into_iter().rev() {
                        queue.push((child, depth + 1));
                    }
                }
                Err(_) => {
                    exclusions.push(ImportExclusion {
                        display_name: safe_display_name(&path),
                        reason: ExclusionReason::UnreadableOrMissing,
                    });
                }
            }
            continue;
        }

        if !meta.is_file() {
            continue;
        }

        scanned_count += 1;
        let display_name = safe_display_name(&path);

        let canonical = match fs::canonicalize(&path) {
            Ok(c) => c,
            Err(_) => {
                exclusions.push(ImportExclusion {
                    display_name,
                    reason: ExclusionReason::UnreadableOrMissing,
                });
                continue;
            }
        };

        if let Some(ref root) = canonical_root {
            if !canonical.starts_with(root) {
                exclusions.push(ImportExclusion {
                    display_name,
                    reason: ExclusionReason::OutsideSelectedRoot,
                });
                continue;
            }
        }

        let Some((kind, mime_type)) =
            classify_extension(canonical.extension().and_then(|e| e.to_str()))
        else {
            exclusions.push(ImportExclusion {
                display_name,
                reason: ExclusionReason::UnsupportedType,
            });
            continue;
        };

        if meta.len() > max_file_bytes {
            exclusions.push(ImportExclusion {
                display_name,
                reason: ExclusionReason::SizeLimitExceeded,
            });
            continue;
        }

        let (size_bytes, sha256) = match hash_file_streaming(&canonical, max_file_bytes) {
            Ok(v) => v,
            Err(AppError::LimitExceeded(_)) => {
                exclusions.push(ImportExclusion {
                    display_name,
                    reason: ExclusionReason::SizeLimitExceeded,
                });
                continue;
            }
            Err(_) => {
                exclusions.push(ImportExclusion {
                    display_name,
                    reason: ExclusionReason::UnreadableOrMissing,
                });
                continue;
            }
        };

        let existing_in_db = service.find_item_id_by_sha256(&sha256)?;
        let dup_in_batch = seen_hashes_in_batch.contains_key(&sha256);
        let is_duplicate = existing_in_db.is_some() || dup_in_batch;
        if !is_duplicate {
            seen_hashes_in_batch.insert(sha256.clone(), display_name.clone());
        }

        candidates.push(PendingPreviewCandidate {
            canonical_path: canonical,
            display_name,
            kind,
            mime_type: mime_type.to_string(),
            size_bytes,
            sha256,
            is_duplicate,
            existing_item_id: existing_in_db,
        });
    }

    Ok(PendingImportPreview {
        preview_id: Uuid::new_v4().to_string(),
        source_label,
        allowed_root: canonical_root,
        candidates,
        exclusions,
    })
}

/// Commits an explicitly previewed import batch into managed storage + durable queued jobs.
/// Supports partial success: individual file failures are reported cleanly without aborting
/// the rest of the batch, and source originals are never modified or deleted.
pub fn commit_import_preview(
    service: &OrganizerAppService,
    preview_store: &ImportPreviewStore,
    preview_id: &str,
    _duplicate_policy: DuplicatePolicy,
) -> AppResult<CommitImportResult> {
    let pending = preview_store.take(preview_id)?;
    let settings = service.get_settings()?;
    let max_file_bytes = u64::from(settings.max_import_file_mb) * 1024 * 1024;

    let actionable: Vec<&PendingPreviewCandidate> = pending
        .candidates
        .iter()
        .filter(|c| !c.is_duplicate)
        .collect();
    let mut skipped_duplicates =
        pending.candidates.iter().filter(|c| c.is_duplicate).count() as u64;

    if actionable.is_empty() {
        return Ok(CommitImportResult {
            batch: None,
            imported_item_ids: Vec::new(),
            skipped_duplicates,
            failures: Vec::new(),
        });
    }

    let batch_id = Uuid::new_v4().to_string();
    service.create_import_batch(&batch_id, actionable.len() as u64)?;

    let mut imported_item_ids = Vec::new();
    let mut failures = Vec::new();

    for cand in actionable {
        // Re-check duplicate right before staging in case of concurrent import.
        if service.find_item_id_by_sha256(&cand.sha256)?.is_some() {
            skipped_duplicates += 1;
            continue;
        }

        let staged = match service.storage().stage_and_commit_file(
            &cand.canonical_path,
            pending.allowed_root.as_deref(),
            max_file_bytes,
        ) {
            Ok(s) => s,
            Err(err) => {
                let safe = err.to_safe_response();
                failures.push(CommitImportFailure {
                    display_name: cand.display_name.clone(),
                    safe_error_code: format!("{:?}", safe.code),
                    message: safe.message,
                });
                continue;
            }
        };

        let raw_stem = Path::new(&cand.display_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cand.display_name)
            .replace(['_', '-'], " ");
        let display_title = validate_display_title(&raw_stem)
            .unwrap_or_else(|_| cand.display_name.chars().take(200).collect());

        let item_id = Uuid::new_v4().to_string();
        let job_id = Uuid::new_v4().to_string();
        let record = NewManagedFileItem {
            id: item_id.clone(),
            display_title,
            original_name: cand.display_name.clone(),
            kind: cand.kind,
            mime_type: cand.mime_type.clone(),
            managed_relpath: staged.managed_relpath.clone(),
            size_bytes: staged.size_bytes,
            sha256: staged.sha256,
            source_label: Some(pending.source_label.clone()),
            original_modified_at: None,
            category_id: "uncategorized".to_string(),
            status: ItemStatus::Queued,
        };

        match service.insert_managed_file_with_job(&record, &batch_id, &job_id) {
            Ok(_) => {
                imported_item_ids.push(item_id);
            }
            Err(AppError::DuplicateFile { .. }) => {
                let _ = service
                    .storage()
                    .remove_managed_file(&staged.managed_relpath);
                skipped_duplicates += 1;
            }
            Err(err) => {
                let _ = service
                    .storage()
                    .remove_managed_file(&staged.managed_relpath);
                let safe = err.to_safe_response();
                failures.push(CommitImportFailure {
                    display_name: cand.display_name.clone(),
                    safe_error_code: format!("{:?}", safe.code),
                    message: safe.message,
                });
            }
        }
    }

    let batch = if imported_item_ids.is_empty() {
        None
    } else {
        service.get_batch_progress(&batch_id)?
    };

    Ok(CommitImportResult {
        batch,
        imported_item_ids,
        skipped_duplicates,
        failures,
    })
}
