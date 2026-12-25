use serde::Serialize;
use thiserror::Error;

/// Stable, non-sensitive error codes safe to surface to UI and diagnostic logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ValidationError,
    NotFound,
    DuplicateFile,
    PathSecurity,
    LimitExceeded,
    StorageIo,
    DatabaseError,
    FtsUnavailable,
    InternalError,
}

/// Internal application error. Must NEVER be serialized directly to logs or UI
/// without passing through `to_safe_response()`.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("validation failed: {0}")]
    Validation(String),

    #[error("resource not found: {0}")]
    NotFound(String),

    #[error("duplicate file detected (existing item {existing_item_id})")]
    DuplicateFile { existing_item_id: String },

    #[error("path security violation: {0}")]
    PathSecurity(String),

    #[error("resource limit exceeded: {0}")]
    LimitExceeded(String),

    #[error("storage IO failure")]
    StorageIo(#[source] std::io::Error),

    #[error("database error")]
    Database(#[source] rusqlite::Error),

    #[error("SQLite FTS5 extension is unavailable")]
    FtsUnavailable,

    #[error("internal failure: {0}")]
    Internal(String),
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::StorageIo(value)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Database(value)
    }
}

/// Redacted error payload crossed over the Tauri IPC boundary.
/// Contains no host absolute paths, raw SQL text, or private user content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeErrorResponse {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_item_id: Option<String>,
}

impl AppError {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Validation(_) => ErrorCode::ValidationError,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::DuplicateFile { .. } => ErrorCode::DuplicateFile,
            Self::PathSecurity(_) => ErrorCode::PathSecurity,
            Self::LimitExceeded(_) => ErrorCode::LimitExceeded,
            Self::StorageIo(_) => ErrorCode::StorageIo,
            Self::Database(_) => ErrorCode::DatabaseError,
            Self::FtsUnavailable => ErrorCode::FtsUnavailable,
            Self::Internal(_) => ErrorCode::InternalError,
        }
    }

    /// Converts an internal error into a safe, redacted response for UI/diagnostics.
    pub fn to_safe_response(&self) -> SafeErrorResponse {
        match self {
            Self::Validation(msg) => SafeErrorResponse {
                code: ErrorCode::ValidationError,
                message: redact_diagnostic_message(msg),
                existing_item_id: None,
            },
            Self::NotFound(entity) => SafeErrorResponse {
                code: ErrorCode::NotFound,
                message: format!(
                    "Requested {} was not found.",
                    redact_diagnostic_message(entity)
                ),
                existing_item_id: None,
            },
            Self::DuplicateFile { existing_item_id } => SafeErrorResponse {
                code: ErrorCode::DuplicateFile,
                message: "An identical file is already saved in your library.".to_string(),
                existing_item_id: Some(existing_item_id.clone()),
            },
            Self::PathSecurity(_) => SafeErrorResponse {
                code: ErrorCode::PathSecurity,
                message: "The requested file path is not allowed.".to_string(),
                existing_item_id: None,
            },
            Self::LimitExceeded(msg) => SafeErrorResponse {
                code: ErrorCode::LimitExceeded,
                message: redact_diagnostic_message(msg),
                existing_item_id: None,
            },
            Self::StorageIo(_) => SafeErrorResponse {
                code: ErrorCode::StorageIo,
                message: "A local storage read or write error occurred.".to_string(),
                existing_item_id: None,
            },
            Self::Database(_) => SafeErrorResponse {
                code: ErrorCode::DatabaseError,
                message: "A local database error occurred.".to_string(),
                existing_item_id: None,
            },
            Self::FtsUnavailable => SafeErrorResponse {
                code: ErrorCode::FtsUnavailable,
                message: "Local full-text search index is unavailable.".to_string(),
                existing_item_id: None,
            },
            Self::Internal(_) => SafeErrorResponse {
                code: ErrorCode::InternalError,
                message: "An unexpected internal error occurred.".to_string(),
                existing_item_id: None,
            },
        }
    }
}

/// Strips Windows/POSIX path-like segments and clamps length so diagnostic
/// messages never leak host filesystem paths or private document text.
pub fn redact_diagnostic_message(input: &str) -> String {
    let mut cleaned = String::with_capacity(input.len().min(160));
    for token in input.split_whitespace() {
        let looks_like_path = token.contains(":\\")
            || token.contains(":/")
            || token.starts_with("\\\\")
            || token.starts_with('/')
            || token.contains('\\');
        if !cleaned.is_empty() {
            cleaned.push(' ');
        }
        if looks_like_path {
            cleaned.push_str("[redacted-path]");
        } else {
            cleaned.push_str(token);
        }
        if cleaned.len() >= 160 {
            cleaned.truncate(160);
            break;
        }
    }
    cleaned
}

pub type AppResult<T> = Result<T, AppError>;
