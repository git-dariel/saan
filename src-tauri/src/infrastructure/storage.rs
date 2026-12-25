use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use image::{ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};
use crate::domain::models::StagedFileInfo;
use crate::domain::validation::{sanitize_extension, validate_item_id, validate_managed_relpath};

const STREAM_CHUNK_BYTES: usize = 64 * 1024;
const PREVIEW_MAX_EDGE: u32 = 960;
const PREVIEW_MAX_PIXELS: u64 = 50_000_000;
const PREVIEW_MAX_ALLOC_BYTES: u64 = 128 * 1024 * 1024;

/// Manages app-owned file storage under `<root>/files/`, `<root>/staging/`, and `<root>/cache/previews/`.
/// Originals outside this directory are ONLY read, never modified or deleted.
#[derive(Debug, Clone)]
pub struct ManagedStorage {
    root_dir: PathBuf,
    files_dir: PathBuf,
    staging_dir: PathBuf,
    previews_dir: PathBuf,
}

impl ManagedStorage {
    pub fn new(root_dir: PathBuf) -> AppResult<Self> {
        let files_dir = root_dir.join("files");
        let staging_dir = root_dir.join("staging");
        let previews_dir = root_dir.join("cache").join("previews");
        fs::create_dir_all(&files_dir)?;
        fs::create_dir_all(&staging_dir)?;
        fs::create_dir_all(&previews_dir)?;

        Ok(Self {
            root_dir,
            files_dir,
            staging_dir,
            previews_dir,
        })
    }

    pub fn db_path(&self) -> PathBuf {
        self.root_dir.join("library.db")
    }

    pub fn staging_dir(&self) -> &Path {
        &self.staging_dir
    }

    pub fn files_dir(&self) -> &Path {
        &self.files_dir
    }

    /// Streams `source_path` into `<root>/staging/` on the same volume while computing
    /// SHA-256 and enforcing `max_bytes`, then atomically renames it into
    /// `<root>/files/<shard>/<uuid>[.<ext>]`.
    ///
    /// - Never modifies or deletes `source_path`.
    /// - Rejects symlinks/junctions on `source_path`.
    /// - If `allowed_root` is provided, rejects any canonical path outside `allowed_root`.
    pub fn stage_and_commit_file(
        &self,
        source_path: &Path,
        allowed_root: Option<&Path>,
        max_bytes: u64,
    ) -> AppResult<StagedFileInfo> {
        if source_path.as_os_str().is_empty() {
            return Err(AppError::PathSecurity("Empty source path.".to_string()));
        }

        // Inspect symlink metadata first so symlinks/junctions are rejected without following.
        let link_meta = fs::symlink_metadata(source_path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                AppError::NotFound("source file".to_string())
            } else {
                AppError::StorageIo(err)
            }
        })?;
        if link_meta.file_type().is_symlink() {
            return Err(AppError::PathSecurity(
                "Symlink sources are not allowed.".to_string(),
            ));
        }
        if !link_meta.is_file() {
            return Err(AppError::PathSecurity(
                "Source path is not a regular file.".to_string(),
            ));
        }

        let canonical_source = fs::canonicalize(source_path)?;

        if let Some(root) = allowed_root {
            let root_meta = fs::symlink_metadata(root)?;
            if root_meta.file_type().is_symlink() {
                return Err(AppError::PathSecurity(
                    "Symlink root is not allowed.".to_string(),
                ));
            }
            let canonical_root = fs::canonicalize(root)?;
            if !canonical_source.starts_with(&canonical_root) {
                return Err(AppError::PathSecurity(
                    "Source path escapes user-selected root.".to_string(),
                ));
            }
        }

        if link_meta.len() > max_bytes {
            return Err(AppError::LimitExceeded(format!(
                "File exceeds maximum allowed size ({max_bytes} bytes)."
            )));
        }

        let file_uuid = Uuid::new_v4().to_string();
        let staging_path = self.staging_dir.join(format!("{file_uuid}.tmp"));

        let stream_result = stream_copy_with_hash(&canonical_source, &staging_path, max_bytes);
        let (size_bytes, sha256) = match stream_result {
            Ok(info) => info,
            Err(err) => {
                let _ = fs::remove_file(&staging_path);
                return Err(err);
            }
        };

        let ext = sanitize_extension(canonical_source.extension().and_then(|e| e.to_str()));
        let shard = &file_uuid[..2];
        let filename = match ext {
            Some(clean_ext) => format!("{file_uuid}.{clean_ext}"),
            None => file_uuid.clone(),
        };
        let managed_relpath = format!("files/{shard}/{filename}");
        validate_managed_relpath(&managed_relpath)?;

        let shard_dir = self.files_dir.join(shard);
        if let Err(err) = fs::create_dir_all(&shard_dir) {
            let _ = fs::remove_file(&staging_path);
            return Err(AppError::StorageIo(err));
        }

        let dest_path = shard_dir.join(&filename);
        if let Err(err) = fs::rename(&staging_path, &dest_path) {
            let _ = fs::remove_file(&staging_path);
            return Err(AppError::StorageIo(err));
        }

        Ok(StagedFileInfo {
            managed_relpath,
            size_bytes,
            sha256,
        })
    }

    /// Resolves a validated managed relative path to an absolute path strictly inside `files/`.
    pub fn resolve_managed_path(&self, relpath: &str) -> AppResult<PathBuf> {
        validate_managed_relpath(relpath)?;
        let candidate = self.root_dir.join(relpath);
        let canonical_files = fs::canonicalize(&self.files_dir)?;
        let canonical_target = fs::canonicalize(&candidate).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                AppError::NotFound("managed file".to_string())
            } else {
                AppError::StorageIo(err)
            }
        })?;

        if !canonical_target.starts_with(&canonical_files) {
            return Err(AppError::PathSecurity(
                "Managed path escaped library directory.".to_string(),
            ));
        }
        Ok(canonical_target)
    }

    /// Safely deletes an owned managed file. Rejects traversal or non-owned paths.
    pub fn remove_managed_file(&self, relpath: &str) -> AppResult<bool> {
        validate_managed_relpath(relpath)?;
        let candidate = self.root_dir.join(relpath);
        let meta = match fs::symlink_metadata(&candidate) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(AppError::StorageIo(err)),
        };

        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(AppError::PathSecurity(
                "Refusing to remove non-regular or symlink path.".to_string(),
            ));
        }

        let canonical_files = fs::canonicalize(&self.files_dir)?;
        let canonical_target = fs::canonicalize(&candidate)?;
        if !canonical_target.starts_with(&canonical_files) {
            return Err(AppError::PathSecurity(
                "Managed path escaped library directory.".to_string(),
            ));
        }

        fs::remove_file(&canonical_target)?;
        Ok(true)
    }

    /// Reconciles leftover staging files and orphan managed files not referenced by SQLite.
    pub fn reconcile_startup(&self, known_relpaths: &HashSet<String>) -> AppResult<(u64, u64)> {
        let mut staging_cleaned: u64 = 0;
        if self.staging_dir.exists() {
            for entry in fs::read_dir(&self.staging_dir)? {
                let entry = entry?;
                let path = entry.path();
                let meta = fs::symlink_metadata(&path)?;
                if meta.is_file() {
                    fs::remove_file(&path)?;
                    staging_cleaned += 1;
                }
            }
        }

        let mut orphans_removed: u64 = 0;
        if self.files_dir.exists() {
            for shard_entry in fs::read_dir(&self.files_dir)? {
                let shard_entry = shard_entry?;
                let shard_path = shard_entry.path();
                let shard_meta = fs::symlink_metadata(&shard_path)?;
                if !shard_meta.is_dir() || shard_meta.file_type().is_symlink() {
                    continue;
                }
                let shard_name = shard_entry.file_name().to_string_lossy().to_string();
                for file_entry in fs::read_dir(&shard_path)? {
                    let file_entry = file_entry?;
                    let file_path = file_entry.path();
                    let file_meta = fs::symlink_metadata(&file_path)?;
                    if !file_meta.is_file() || file_meta.file_type().is_symlink() {
                        continue;
                    }
                    let file_name = file_entry.file_name().to_string_lossy().to_string();
                    let relpath = format!("files/{shard_name}/{file_name}");
                    if !known_relpaths.contains(&relpath) {
                        fs::remove_file(&file_path)?;
                        orphans_removed += 1;
                    }
                }
            }
        }

        Ok((staging_cleaned, orphans_removed))
    }

    /// Generates (or loads cached) EXIF-stripped PNG preview thumbnail for an owned image.
    /// Re-encoding via `image` into PNG strips all EXIF/GPS metadata automatically.
    pub fn get_or_generate_image_preview(
        &self,
        item_id: &str,
        managed_relpath: &str,
    ) -> AppResult<Vec<u8>> {
        let clean_id = validate_item_id(item_id)?;
        let cache_path = self.previews_dir.join(format!("{clean_id}.png"));
        if cache_path.is_file() {
            if let Ok(bytes) = fs::read(&cache_path) {
                return Ok(bytes);
            }
        }

        let source_path = self.resolve_managed_path(managed_relpath)?;
        let mut reader = ImageReader::open(&source_path)?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        limits.max_alloc = Some(PREVIEW_MAX_ALLOC_BYTES);
        reader.limits(limits);

        let (w, h) = reader
            .into_dimensions()
            .map_err(|_| AppError::Validation("Image could not be decoded for preview.".into()))?;
        if u64::from(w).saturating_mul(u64::from(h)) > PREVIEW_MAX_PIXELS {
            return Err(AppError::LimitExceeded(
                "Image exceeds safe pixel dimensions for preview.".into(),
            ));
        }

        let mut decode_reader = ImageReader::open(&source_path)?;
        let mut decode_limits = Limits::default();
        decode_limits.max_image_width = Some(12_000);
        decode_limits.max_image_height = Some(12_000);
        decode_limits.max_alloc = Some(PREVIEW_MAX_ALLOC_BYTES);
        decode_reader.limits(decode_limits);

        let img = decode_reader
            .decode()
            .map_err(|_| AppError::Validation("Image could not be decoded for preview.".into()))?;
        let resized = img.thumbnail(PREVIEW_MAX_EDGE, PREVIEW_MAX_EDGE);

        let mut png_bytes = Vec::new();
        resized
            .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .map_err(|_| AppError::Internal("Failed to encode PNG preview.".into()))?;

        // Write cache atomically via temp file.
        let tmp_cache = self
            .previews_dir
            .join(format!("{clean_id}.{}.tmp", Uuid::new_v4()));
        if fs::write(&tmp_cache, &png_bytes).is_ok() {
            let _ = fs::rename(&tmp_cache, &cache_path);
        }

        Ok(png_bytes)
    }

    pub fn remove_preview_cache(&self, item_id: &str) {
        if let Ok(clean_id) = validate_item_id(item_id) {
            let cache_path = self.previews_dir.join(format!("{clean_id}.png"));
            let _ = fs::remove_file(cache_path);
        }
    }

    /// Streams an owned managed file (or inline UTF-8 bytes) to a user-selected destination
    /// via temp file + atomic rename in the destination folder.
    pub fn export_managed_copy(&self, managed_relpath: &str, dest_path: &Path) -> AppResult<u64> {
        let source = self.resolve_managed_path(managed_relpath)?;
        let Some(parent) = dest_path.parent() else {
            return Err(AppError::PathSecurity(
                "Invalid export destination.".to_string(),
            ));
        };
        if !parent.is_dir() {
            return Err(AppError::PathSecurity(
                "Export destination directory does not exist.".to_string(),
            ));
        }
        let tmp_dest = parent.join(format!(".pio-export-{}.tmp", Uuid::new_v4()));
        let copy_res = (|| -> AppResult<u64> {
            let mut reader = File::open(&source)?;
            let mut writer = File::create(&tmp_dest)?;
            let mut buf = [0u8; STREAM_CHUNK_BYTES];
            let mut total = 0u64;
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                total = total.saturating_add(n as u64);
            }
            writer.flush()?;
            writer.sync_all()?;
            Ok(total)
        })();

        match copy_res {
            Ok(bytes) => {
                if let Err(err) = fs::rename(&tmp_dest, dest_path) {
                    let _ = fs::remove_file(&tmp_dest);
                    return Err(AppError::StorageIo(err));
                }
                Ok(bytes)
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_dest);
                Err(err)
            }
        }
    }

    pub fn export_inline_bytes(&self, bytes: &[u8], dest_path: &Path) -> AppResult<u64> {
        let Some(parent) = dest_path.parent() else {
            return Err(AppError::PathSecurity(
                "Invalid export destination.".to_string(),
            ));
        };
        if !parent.is_dir() {
            return Err(AppError::PathSecurity(
                "Export destination directory does not exist.".to_string(),
            ));
        }
        let tmp_dest = parent.join(format!(".pio-export-{}.tmp", Uuid::new_v4()));
        let write_res = (|| -> AppResult<()> {
            let mut writer = File::create(&tmp_dest)?;
            writer.write_all(bytes)?;
            writer.flush()?;
            writer.sync_all()?;
            Ok(())
        })();
        match write_res {
            Ok(()) => {
                if let Err(err) = fs::rename(&tmp_dest, dest_path) {
                    let _ = fs::remove_file(&tmp_dest);
                    return Err(AppError::StorageIo(err));
                }
                Ok(bytes.len() as u64)
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_dest);
                Err(err)
            }
        }
    }
}

fn stream_copy_with_hash(
    source_path: &Path,
    staging_path: &Path,
    max_bytes: u64,
) -> AppResult<(u64, String)> {
    let mut reader = File::open(source_path)?;
    let mut writer = File::create(staging_path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; STREAM_CHUNK_BYTES];
    let mut total: u64 = 0;

    loop {
        let read_count = reader.read(&mut buffer)?;
        if read_count == 0 {
            break;
        }
        total = total
            .checked_add(read_count as u64)
            .ok_or_else(|| AppError::LimitExceeded("File size overflow.".to_string()))?;
        if total > max_bytes {
            return Err(AppError::LimitExceeded(format!(
                "File exceeds maximum allowed size ({max_bytes} bytes)."
            )));
        }
        hasher.update(&buffer[..read_count]);
        writer.write_all(&buffer[..read_count])?;
    }

    writer.flush()?;
    writer.sync_all()?;

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }

    Ok((total, hex))
}
