use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Image,
    Pdf,
    Docx,
    Text,
    Note,
    Url,
}

impl ItemKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Text => "text",
            Self::Note => "note",
            Self::Url => "url",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "image" => Some(Self::Image),
            "pdf" => Some(Self::Pdf),
            "docx" => Some(Self::Docx),
            "text" => Some(Self::Text),
            "note" => Some(Self::Note),
            "url" => Some(Self::Url),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemStatus {
    Queued,
    Processing,
    Ready,
    Partial,
    Failed,
    Cancelled,
}

impl ItemStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Processing => "processing",
            Self::Ready => "ready",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "processing" => Some(Self::Processing),
            "ready" => Some(Self::Ready),
            "partial" => Some(Self::Partial),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagOrigin {
    Rule,
    Manual,
}

impl TagOrigin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Manual => "manual",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "rule" => Some(Self::Rule),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub label: String,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemTag {
    pub label: String,
    pub origin: TagOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub id: String,
    pub display_title: String,
    pub original_name: String,
    pub kind: ItemKind,
    pub mime_type: String,
    pub managed_relpath: Option<String>,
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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInlineItemRequest {
    pub kind: ItemKind,
    pub title: Option<String>,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct NewManagedFileItem {
    pub id: String,
    pub display_title: String,
    pub original_name: String,
    pub kind: ItemKind,
    pub mime_type: String,
    pub managed_relpath: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub source_label: Option<String>,
    pub original_modified_at: Option<String>,
    pub category_id: String,
    pub status: ItemStatus,
}

#[derive(Debug, Clone)]
pub struct SystemExtractionUpdate {
    pub item_id: String,
    pub suggested_title: Option<String>,
    pub suggested_category_id: Option<String>,
    pub extracted_text: String,
    pub status: ItemStatus,
    pub status_note: Option<String>,
    pub diagnostic_code: Option<String>,
    pub extraction_version: i64,
    pub rule_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OcrLanguagePreference {
    #[serde(rename = "eng")]
    Eng,
    #[serde(rename = "eng+fil")]
    EngFil,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConcurrencyProfile {
    #[default]
    Auto,
    Low,
    Balanced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub schema_version: u32,
    pub theme: ThemePreference,
    pub ocr_language: OcrLanguagePreference,
    pub max_import_file_mb: u32,
    pub onboarding_completed: bool,
    #[serde(default)]
    pub concurrency_profile: ConcurrencyProfile,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            theme: ThemePreference::System,
            ocr_language: OcrLanguagePreference::Eng,
            max_import_file_mb: 50,
            onboarding_completed: false,
            concurrency_profile: ConcurrencyProfile::Auto,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsRequest {
    pub theme: Option<ThemePreference>,
    pub ocr_language: Option<OcrLanguagePreference>,
    pub max_import_file_mb: Option<u32>,
    pub onboarding_completed: Option<bool>,
    pub concurrency_profile: Option<ConcurrencyProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSummary {
    pub item_count: u64,
    pub managed_file_count: u64,
    pub total_size_bytes: u64,
    pub fts5_available: bool,
    pub schema_version: i64,
    pub category_counts: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupRecoveryReport {
    pub staging_files_cleaned: u64,
    pub orphan_managed_files_removed: u64,
    pub interrupted_jobs_reset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFileInfo {
    pub managed_relpath: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    UnsupportedType,
    SymlinkSkipped,
    OutsideSelectedRoot,
    SizeLimitExceeded,
    UnreadableOrMissing,
    ScanLimitReached,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreviewFile {
    pub display_name: String,
    pub kind: ItemKind,
    pub mime_type: String,
    pub size_bytes: u64,
    pub is_duplicate: bool,
    pub existing_item_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportExclusion {
    pub display_name: String,
    pub reason: ExclusionReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub preview_id: String,
    pub source_label: String,
    pub supported_files: Vec<ImportPreviewFile>,
    pub exclusions: Vec<ImportExclusion>,
    pub total_supported_count: u64,
    pub total_supported_bytes: u64,
    pub duplicate_count: u64,
    pub excluded_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicatePolicy {
    #[default]
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobItemSnapshot {
    pub job_id: String,
    pub item_id: String,
    pub name: String,
    pub kind: ItemKind,
    pub size_bytes: u64,
    pub state: ItemStatus,
    pub attempts: i64,
    pub detail: Option<String>,
    pub safe_error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgressSnapshot {
    pub batch_id: String,
    pub created_at: String,
    pub cancelled: bool,
    pub total_count: u64,
    pub queued_count: u64,
    pub processing_count: u64,
    pub ready_count: u64,
    pub partial_count: u64,
    pub failed_count: u64,
    pub cancelled_count: u64,
    pub items: Vec<JobItemSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitImportFailure {
    pub display_name: String,
    pub safe_error_code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitImportResult {
    pub batch: Option<BatchProgressSnapshot>,
    pub imported_item_ids: Vec<String>,
    pub skipped_duplicates: u64,
    pub failures: Vec<CommitImportFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedJob {
    pub job_id: String,
    pub batch_id: Option<String>,
    pub item_id: String,
    pub job_type: String,
    pub attempts: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibrarySortBy {
    #[default]
    Newest,
    Oldest,
    Title,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryQueryRequest {
    pub kind: Option<ItemKind>,
    pub category_id: Option<String>,
    pub status: Option<ItemStatus>,
    #[serde(default)]
    pub sort_by: LibrarySortBy,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryQueryResponse {
    pub items: Vec<LibraryItem>,
    pub total_count: u64,
    pub has_more: bool,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPreviewPayload {
    pub preview_kind: String,
    pub mime_type: String,
    pub data_url: Option<String>,
    pub text_excerpt: Option<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBackupResult {
    pub destination_label: String,
    pub item_count: u64,
    pub file_count: u64,
    pub archive_size_bytes: u64,
    pub format_version: u32,
    pub unencrypted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreLibraryResult {
    pub restored_library_label: String,
    pub item_count: u64,
    pub file_count: u64,
    pub rebuilt_fts_count: u64,
    pub format_version: u32,
    pub warnings: Vec<String>,
}
