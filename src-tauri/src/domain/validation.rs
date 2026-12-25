use crate::domain::error::{AppError, AppResult};
use crate::domain::models::ItemKind;

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_INLINE_CONTENT_BYTES: usize = 2 * 1024 * 1024; // 2 MiB
pub const MAX_TAG_CHARS: usize = 64;
pub const MAX_CATEGORY_ID_CHARS: usize = 64;
pub const MIN_IMPORT_LIMIT_MB: u32 = 1;
pub const MAX_IMPORT_LIMIT_MB: u32 = 512;

pub fn validate_display_title(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Display title cannot be empty.".to_string(),
        ));
    }
    if trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::Validation(format!(
            "Display title must be at most {MAX_TITLE_CHARS} characters."
        )));
    }
    if trimmed.chars().any(|c| c.is_control() && c != ' ') {
        return Err(AppError::Validation(
            "Display title contains invalid control characters.".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_inline_content(kind: ItemKind, raw: &str) -> AppResult<String> {
    if !matches!(kind, ItemKind::Note | ItemKind::Url) {
        return Err(AppError::Validation(
            "Inline items must be of kind note or url.".to_string(),
        ));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Content cannot be empty.".to_string()));
    }
    if trimmed.len() > MAX_INLINE_CONTENT_BYTES {
        return Err(AppError::LimitExceeded(
            "Inline note or link exceeds maximum size limit (2 MB).".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_item_id(id: &str) -> AppResult<&str> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::Validation("Invalid item identifier.".to_string()));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::Validation(
            "Item identifier contains unsupported characters.".to_string(),
        ));
    }
    Ok(trimmed)
}

pub fn validate_category_id(id: &str) -> AppResult<&str> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CATEGORY_ID_CHARS {
        return Err(AppError::Validation(
            "Invalid category identifier.".to_string(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(AppError::Validation(
            "Category identifier contains unsupported characters.".to_string(),
        ));
    }
    Ok(trimmed)
}

pub fn normalize_tag(raw: &str) -> AppResult<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Tag cannot be empty.".to_string()));
    }
    if trimmed.chars().count() > MAX_TAG_CHARS {
        return Err(AppError::Validation(format!(
            "Tag must be at most {MAX_TAG_CHARS} characters."
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::Validation(
            "Tag contains invalid control characters.".to_string(),
        ));
    }
    let normalized = trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    Ok((trimmed.to_string(), normalized))
}

pub fn validate_import_limit_mb(limit_mb: u32) -> AppResult<u32> {
    if !(MIN_IMPORT_LIMIT_MB..=MAX_IMPORT_LIMIT_MB).contains(&limit_mb) {
        return Err(AppError::Validation(format!(
            "Max import file size must be between {MIN_IMPORT_LIMIT_MB} MB and {MAX_IMPORT_LIMIT_MB} MB."
        )));
    }
    Ok(limit_mb)
}

/// Validates that a stored managed relative path is strictly under `files/`
/// with no traversal (`..`), drive letters, absolute roots, backslashes, or null bytes.
pub fn validate_managed_relpath(relpath: &str) -> AppResult<()> {
    if relpath.is_empty()
        || relpath.contains('\0')
        || relpath.contains('\\')
        || relpath.contains(':')
        || relpath.starts_with('/')
    {
        return Err(AppError::PathSecurity(
            "Invalid managed relative path syntax.".to_string(),
        ));
    }

    let parts: Vec<&str> = relpath.split('/').collect();
    if parts.len() != 3 || parts[0] != "files" {
        return Err(AppError::PathSecurity(
            "Managed path must follow files/<shard>/<filename> layout.".to_string(),
        ));
    }

    for segment in &parts[1..] {
        if segment.is_empty() || *segment == "." || *segment == ".." || segment.contains("..") {
            return Err(AppError::PathSecurity(
                "Managed path segment failed traversal check.".to_string(),
            ));
        }
        if !segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            return Err(AppError::PathSecurity(
                "Managed path contains disallowed characters.".to_string(),
            ));
        }
    }

    Ok(())
}

/// Sanitizes an optional file extension to a safe ASCII lowercase token (max 10 chars).
pub fn sanitize_extension(ext: Option<&str>) -> Option<String> {
    let raw = ext?.trim().trim_start_matches('.');
    if raw.is_empty() || raw.len() > 10 {
        return None;
    }
    if !raw.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(raw.to_ascii_lowercase())
}
