use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::domain::classification::ExtractedField;
use crate::domain::error::{AppError, AppResult};
use crate::domain::models::{
    Category, ExportBackupResult, ItemKind, ItemStatus, ItemTag, RestoreLibraryResult,
};
use crate::domain::validation::{validate_item_id, validate_managed_relpath};
use crate::infrastructure::db::{utc_now_rfc3339, Database};
use crate::infrastructure::repositories;
use crate::infrastructure::storage::ManagedStorage;

pub const PORTABLE_FORMAT_VERSION: u32 = 1;
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct BackupLimits {
    pub max_archive_entries: usize,
    pub max_manifest_bytes: u64,
    pub max_single_file_bytes: u64,
    pub max_total_restore_bytes: u64,
}

impl Default for BackupLimits {
    fn default() -> Self {
        Self {
            max_archive_entries: 10_000,
            max_manifest_bytes: 16 * 1024 * 1024,
            max_single_file_bytes: 256 * 1024 * 1024,
            max_total_restore_bytes: 2 * 1024 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedItemRecord {
    pub id: String,
    pub display_title: String,
    pub original_name: String,
    pub kind: ItemKind,
    pub mime_type: String,
    pub archive_relpath: Option<String>,
    pub size_bytes: u64,
    pub sha256: Option<String>,
    pub source_label: Option<String>,
    pub imported_at: String,
    pub original_modified_at: Option<String>,
    pub category_id: String,
    pub category_overridden: bool,
    pub title_overridden: bool,
    pub status: ItemStatus,
    pub status_note: Option<String>,
    pub diagnostic_code: Option<String>,
    pub extracted_text: String,
    pub extraction_version: i64,
    pub tags: Vec<ItemTag>,
    pub extracted_fields: Vec<ExtractedField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableManifestV1 {
    pub format_version: u32,
    pub exported_at: String,
    pub app_version: String,
    pub encryption: String,
    pub item_count: u64,
    pub categories: Vec<Category>,
    pub items: Vec<ExportedItemRecord>,
}

fn hex_digest(digest: &[u8]) -> String {
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn safe_dest_label(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("backup.zip")
        .to_string()
}

/// Exports a consistent snapshot of the library (metadata, notes, URLs, tags, extracted fields,
/// and managed copies under `files/`) to a plaintext Portable Format v1 ZIP archive.
/// Uses temp-file staging on the destination volume + atomic rename, never includes host absolute
/// paths, transient caches, jobs, logs, or secrets, and supports cooperative cancellation.
pub fn export_library_to_zip(
    db: &Database,
    storage: &ManagedStorage,
    dest_zip: &Path,
    cancelled: &AtomicBool,
) -> AppResult<ExportBackupResult> {
    if cancelled.load(Ordering::SeqCst) {
        return Err(AppError::Validation("Export cancelled.".to_string()));
    }

    let Some(parent_dir) = dest_zip.parent() else {
        return Err(AppError::PathSecurity(
            "Invalid export destination path.".to_string(),
        ));
    };
    if !parent_dir.is_dir() {
        return Err(AppError::PathSecurity(
            "Export destination directory does not exist.".to_string(),
        ));
    }

    // Read a consistent metadata snapshot from SQLite.
    let categories = repositories::list_categories(db)?;
    let items = repositories::list_items(db, Some(2000))?;
    let mut exported_records = Vec::with_capacity(items.len());
    for item in items {
        let fields = repositories::list_item_extracted_fields(db, &item.id)?;
        exported_records.push(ExportedItemRecord {
            id: item.id,
            display_title: item.display_title,
            original_name: item.original_name,
            kind: item.kind,
            mime_type: item.mime_type,
            archive_relpath: item.managed_relpath,
            size_bytes: item.size_bytes,
            sha256: item.sha256,
            source_label: item.source_label,
            imported_at: item.imported_at,
            original_modified_at: item.original_modified_at,
            category_id: item.category_id,
            category_overridden: item.category_overridden,
            title_overridden: item.title_overridden,
            status: item.status,
            status_note: item.status_note,
            diagnostic_code: item.diagnostic_code,
            extracted_text: item.extracted_text,
            extraction_version: item.extraction_version,
            tags: item.tags,
            extracted_fields: fields,
        });
    }

    let tmp_path = parent_dir.join(format!(".pio-backup-{}.tmp", Uuid::new_v4()));
    let write_res = (|| -> AppResult<(u64, u64)> {
        let file = File::create(&tmp_path)?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut file_count: u64 = 0;

        for rec in &exported_records {
            if cancelled.load(Ordering::SeqCst) {
                return Err(AppError::Validation("Export cancelled.".to_string()));
            }
            if let Some(ref relpath) = rec.archive_relpath {
                validate_managed_relpath(relpath)?;
                let managed_path = storage.resolve_managed_path(relpath)?;

                zip.start_file(relpath.as_str(), options)
                    .map_err(|_| AppError::Internal("Failed to create archive entry.".into()))?;

                let mut reader = File::open(&managed_path)?;
                let mut hasher = Sha256::new();
                let mut buf = [0u8; STREAM_CHUNK_BYTES];
                let mut copied: u64 = 0;

                loop {
                    if cancelled.load(Ordering::SeqCst) {
                        return Err(AppError::Validation("Export cancelled.".to_string()));
                    }
                    let n = reader.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                    zip.write_all(&buf[..n])?;
                    copied = copied.saturating_add(n as u64);
                }

                // Verify integrity against canonical SHA-256 while exporting.
                let actual_hash = hex_digest(&hasher.finalize());
                if let Some(ref expected) = rec.sha256 {
                    if &actual_hash != expected {
                        return Err(AppError::Internal(
                            "Managed file checksum mismatch detected during export.".to_string(),
                        ));
                    }
                }
                if copied != rec.size_bytes {
                    return Err(AppError::Internal(
                        "Managed file size mismatch detected during export.".to_string(),
                    ));
                }
                file_count += 1;
            }
        }

        let manifest = PortableManifestV1 {
            format_version: PORTABLE_FORMAT_VERSION,
            exported_at: utc_now_rfc3339(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            encryption: "none".to_string(),
            item_count: exported_records.len() as u64,
            categories,
            items: exported_records,
        };
        let manifest_json = serde_json::to_vec_pretty(&manifest)
            .map_err(|_| AppError::Internal("Failed to serialize backup manifest.".into()))?;

        zip.start_file("manifest.json", options)
            .map_err(|_| AppError::Internal("Failed to write manifest entry.".into()))?;
        zip.write_all(&manifest_json)?;

        let inner_file = zip
            .finish()
            .map_err(|_| AppError::Internal("Failed to finalize backup archive.".into()))?;
        inner_file.sync_all()?;

        let archive_bytes = fs::metadata(&tmp_path)?.len();
        Ok((file_count, archive_bytes))
    })();

    match write_res {
        Ok((file_count, archive_size_bytes)) => {
            if cancelled.load(Ordering::SeqCst) {
                let _ = fs::remove_file(&tmp_path);
                return Err(AppError::Validation("Export cancelled.".to_string()));
            }
            if let Err(err) = fs::rename(&tmp_path, dest_zip) {
                let _ = fs::remove_file(&tmp_path);
                return Err(AppError::StorageIo(err));
            }
            Ok(ExportBackupResult {
                destination_label: safe_dest_label(dest_zip),
                item_count: repositories::list_items(db, Some(2000))?.len() as u64,
                file_count,
                archive_size_bytes,
                format_version: PORTABLE_FORMAT_VERSION,
                unencrypted: true,
            })
        }
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

/// Validates a Portable Format v1 ZIP archive and restores it into a brand-new isolated library
/// directory under `target_parent_dir` (never overwriting the live library).
/// Enforces archive bounds, safe paths, exact SHA-256 checksums, and atomic staging cleanup on error.
pub fn restore_backup_to_new_library(
    zip_path: &Path,
    target_parent_dir: &Path,
    limits: &BackupLimits,
    cancelled: &AtomicBool,
) -> AppResult<(PathBuf, RestoreLibraryResult)> {
    if cancelled.load(Ordering::SeqCst) {
        return Err(AppError::Validation("Restore cancelled.".to_string()));
    }

    let link_meta = fs::symlink_metadata(zip_path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            AppError::NotFound("backup archive".to_string())
        } else {
            AppError::StorageIo(err)
        }
    })?;
    if link_meta.file_type().is_symlink() || !link_meta.is_file() {
        return Err(AppError::PathSecurity(
            "Backup path must be a regular non-symlink file.".to_string(),
        ));
    }

    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))
        .map_err(|_| AppError::Validation("Backup file is not a valid ZIP archive.".to_string()))?;

    if archive.len() > limits.max_archive_entries {
        return Err(AppError::LimitExceeded(
            "Backup archive exceeds maximum safe entry count.".to_string(),
        ));
    }

    // 1. Validate EVERY entry name in the archive against traversal/unsafe paths first.
    let mut archive_entries: HashSet<String> = HashSet::with_capacity(archive.len());
    for idx in 0..archive.len() {
        let entry = archive
            .by_index(idx)
            .map_err(|_| AppError::Validation("Backup archive contains corrupted entry.".into()))?;
        let name = entry
            .name()
            .map_err(|_| AppError::Validation("Backup archive has unreadable entry name.".into()))?
            .into_owned();

        if name != "manifest.json" {
            validate_managed_relpath(&name)?;
        }
        if !archive_entries.insert(name) {
            return Err(AppError::Validation(
                "Backup archive contains duplicate entry paths.".to_string(),
            ));
        }
    }

    if !archive_entries.contains("manifest.json") {
        return Err(AppError::Validation(
            "Backup archive is missing manifest.json.".to_string(),
        ));
    }

    // 2. Read & parse manifest.json within strict byte cap.
    let manifest: PortableManifestV1 = {
        let entry = archive
            .by_name("manifest.json")
            .map_err(|_| AppError::Validation("Could not open manifest.json.".to_string()))?;
        let mut buf = Vec::new();
        entry
            .take(limits.max_manifest_bytes.saturating_add(1))
            .read_to_end(&mut buf)?;
        if (buf.len() as u64) > limits.max_manifest_bytes {
            return Err(AppError::LimitExceeded(
                "Backup manifest exceeds maximum safe size.".to_string(),
            ));
        }
        serde_json::from_slice(&buf)
            .map_err(|_| AppError::Validation("Backup manifest.json is malformed.".to_string()))?
    };

    if manifest.format_version != PORTABLE_FORMAT_VERSION {
        return Err(AppError::Validation(format!(
            "Unsupported backup format version ({}). Expected version {}.",
            manifest.format_version, PORTABLE_FORMAT_VERSION
        )));
    }
    if manifest.encryption != "none" {
        return Err(AppError::Validation(
            "Unsupported backup encryption mode.".to_string(),
        ));
    }
    if manifest.item_count != manifest.items.len() as u64 {
        return Err(AppError::Validation(
            "Backup manifest item count does not match items list.".to_string(),
        ));
    }

    // Validate item IDs and archive references before creating staging directory.
    let mut seen_item_ids: HashSet<String> = HashSet::with_capacity(manifest.items.len());
    for item in &manifest.items {
        validate_item_id(&item.id)?;
        if !seen_item_ids.insert(item.id.clone()) {
            return Err(AppError::Validation(
                "Backup manifest contains duplicate item IDs.".to_string(),
            ));
        }
        if let Some(ref relpath) = item.archive_relpath {
            validate_managed_relpath(relpath)?;
            if !archive_entries.contains(relpath) {
                return Err(AppError::Validation(
                    "Backup archive is missing a referenced managed file.".to_string(),
                ));
            }
            if item.sha256.as_deref().unwrap_or("").is_empty() {
                return Err(AppError::Validation(
                    "Backup manifest is missing SHA-256 checksum for a managed file.".to_string(),
                ));
            }
        }
    }

    // 3. Stage restore into a fresh isolated directory; clean up entirely on any failure.
    fs::create_dir_all(target_parent_dir)?;
    let staging_root = target_parent_dir.join(format!(".pio-restore-staging-{}", Uuid::new_v4()));

    let restore_res = (|| -> AppResult<(u64, u64, Vec<String>)> {
        let storage = ManagedStorage::new(staging_root.clone())?;
        let mut total_restored_bytes: u64 = 0;
        let mut file_count: u64 = 0;

        // Extract and verify every referenced managed file with SHA-256 + byte bounds.
        for item in &manifest.items {
            if cancelled.load(Ordering::SeqCst) {
                return Err(AppError::Validation("Restore cancelled.".to_string()));
            }
            let Some(ref relpath) = item.archive_relpath else {
                continue;
            };
            let expected_hash = item.sha256.as_deref().unwrap_or("");

            let dest_path = staging_root.join(relpath);
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)?;
            }

            let entry = archive
                .by_name(relpath)
                .map_err(|_| AppError::Validation("Referenced file missing in archive.".into()))?;
            let mut limited = entry.take(limits.max_single_file_bytes.saturating_add(1));
            let mut writer = File::create(&dest_path)?;
            let mut hasher = Sha256::new();
            let mut buf = [0u8; STREAM_CHUNK_BYTES];
            let mut copied: u64 = 0;

            loop {
                if cancelled.load(Ordering::SeqCst) {
                    return Err(AppError::Validation("Restore cancelled.".to_string()));
                }
                let n = limited.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                copied = copied.saturating_add(n as u64);
                if copied > limits.max_single_file_bytes {
                    return Err(AppError::LimitExceeded(
                        "Backup entry exceeds maximum single-file restore limit.".to_string(),
                    ));
                }
                total_restored_bytes = total_restored_bytes.saturating_add(n as u64);
                if total_restored_bytes > limits.max_total_restore_bytes {
                    return Err(AppError::LimitExceeded(
                        "Backup exceeds maximum total restore size limit.".to_string(),
                    ));
                }
                hasher.update(&buf[..n]);
                writer.write_all(&buf[..n])?;
            }
            writer.flush()?;
            writer.sync_all()?;

            let actual_hash = hex_digest(&hasher.finalize());
            if actual_hash != expected_hash || copied != item.size_bytes {
                return Err(AppError::Validation(
                    "Backup checksum or size verification failed (archive may be tampered or corrupted)."
                        .to_string(),
                ));
            }
            file_count += 1;
        }

        // Populate fresh SQLite database and rebuild FTS5 from canonical restored rows.
        let mut db = Database::open(&storage.db_path())?;
        {
            let tx = db.conn_mut().transaction()?;
            for cat in &manifest.categories {
                tx.execute(
                    "INSERT OR IGNORE INTO categories (id, label, is_builtin) VALUES (?1, ?2, ?3)",
                    params![cat.id, cat.label, i64::from(cat.is_builtin)],
                )?;
            }

            for item in &manifest.items {
                let size_i64 = i64::try_from(item.size_bytes).unwrap_or(0);
                tx.execute(
                    "INSERT INTO items (
                        id, display_title, original_name, kind, mime_type, managed_relpath,
                        size_bytes, sha256, source_label, imported_at, original_modified_at,
                        category_id, category_override, title_override, status, status_note,
                        diagnostic_code, extracted_text, extraction_version
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6,
                        ?7, ?8, ?9, ?10, ?11,
                        ?12, ?13, ?14, ?15, ?16,
                        ?17, ?18, ?19
                     )",
                    params![
                        item.id,
                        item.display_title,
                        item.original_name,
                        item.kind.as_str(),
                        item.mime_type,
                        item.archive_relpath,
                        size_i64,
                        item.sha256,
                        item.source_label,
                        item.imported_at,
                        item.original_modified_at,
                        item.category_id,
                        i64::from(item.category_overridden),
                        i64::from(item.title_overridden),
                        item.status.as_str(),
                        item.status_note,
                        item.diagnostic_code,
                        item.extracted_text,
                        item.extraction_version
                    ],
                )?;

                for tag in &item.tags {
                    let normalized = tag.label.trim().to_lowercase();
                    if normalized.is_empty() {
                        continue;
                    }
                    tx.execute(
                        "INSERT INTO tags (label, normalized_label) VALUES (?1, ?2)
                         ON CONFLICT(normalized_label) DO NOTHING",
                        params![tag.label, normalized],
                    )?;
                    let tag_id: i64 = tx.query_row(
                        "SELECT id FROM tags WHERE normalized_label = ?1",
                        params![normalized],
                        |r| r.get(0),
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO item_tags (item_id, tag_id, origin) VALUES (?1, ?2, ?3)",
                        params![item.id, tag_id, tag.origin.as_str()],
                    )?;
                }

                for field in &item.extracted_fields {
                    tx.execute(
                        "INSERT INTO extraction_metadata (
                            item_id, field, value, source_range, rule_id, user_confirmed
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            item.id,
                            field.field,
                            field.value,
                            field.source_range,
                            field.rule_id,
                            i64::from(field.user_confirmed)
                        ],
                    )?;
                }
            }
            tx.commit()?;
        }

        let rebuilt_fts = db.rebuild_fts_index()?;
        let mut warnings = Vec::new();
        let failed_or_partial = manifest
            .items
            .iter()
            .filter(|i| matches!(i.status, ItemStatus::Failed | ItemStatus::Partial))
            .count();
        if failed_or_partial > 0 {
            warnings.push(format!(
                "{failed_or_partial} restored item(s) had partial or failed extraction status and can be retried."
            ));
        }

        // Explicitly drop DB before renaming directory on Windows so SQLite file handles close.
        drop(db);
        Ok((file_count, rebuilt_fts, warnings))
    })();

    match restore_res {
        Ok((file_count, rebuilt_fts_count, warnings)) => {
            let short_id = &Uuid::new_v4().to_string()[..8];
            let final_label = format!("restored-library-{short_id}");
            let final_dir = target_parent_dir.join(&final_label);
            if let Err(err) = fs::rename(&staging_root, &final_dir) {
                let _ = fs::remove_dir_all(&staging_root);
                return Err(AppError::StorageIo(err));
            }
            Ok((
                final_dir,
                RestoreLibraryResult {
                    restored_library_label: final_label,
                    item_count: manifest.items.len() as u64,
                    file_count,
                    rebuilt_fts_count,
                    format_version: manifest.format_version,
                    warnings,
                },
            ))
        }
        Err(err) => {
            let _ = fs::remove_dir_all(&staging_root);
            Err(err)
        }
    }
}
