export type ItemKind = "image" | "pdf" | "docx" | "text" | "note" | "url";

export type ItemStatus =
  "queued" | "processing" | "ready" | "partial" | "failed" | "cancelled";

export type CategoryId =
  | "receipts"
  | "documents"
  | "study"
  | "housing"
  | "notes"
  | "links"
  | "uncategorized";

export interface CategoryDefinition {
  id: CategoryId;
  label: string;
}

export interface LibraryItem {
  id: string;
  displayTitle: string;
  originalName: string;
  kind: ItemKind;
  mimeType: string;
  sizeBytes: number;
  importedAt: string;
  categoryId: CategoryId;
  categoryOverridden: boolean;
  status: ItemStatus;
  statusNote?: string;
  extractedText: string;
  tags: string[];
  sourceLabel?: string;
  diagnosticCode?: string;
  /** True when backed by synthetic Phase 02 preview data rather than local SQLite. */
  isMockData: boolean;
}

export interface SearchFilters {
  kind?: ItemKind | "all";
  categoryId?: CategoryId | "all";
  dateRange?: "all" | "7d" | "30d" | "1y";
  maxAmount?: number | null;
  minAmount?: number | null;
}

export interface SearchQuery {
  text: string;
  filters: SearchFilters;
  limit?: number;
  offset?: number;
}

export type MatchReason =
  | "Matched title"
  | "Matched filename"
  | "Matched document text"
  | "Matched category"
  | "Matched tag"
  | "Matched synonym"
  | "Matched similar spelling"
  | "Matched amount filter";

export interface SearchResult {
  item: LibraryItem;
  snippet: string;
  matchReasons: MatchReason[];
  score: number;
}

export interface SearchResponse {
  results: SearchResult[];
  totalCount: number;
  hasMore: boolean;
  limit: number;
  offset: number;
  guidance?: string | null;
  elapsedMs?: number;
}

export type ExclusionReason =
  | "unsupported_type"
  | "symlink_skipped"
  | "outside_selected_root"
  | "size_limit_exceeded"
  | "unreadable_or_missing"
  | "scan_limit_reached";

export interface ImportPreviewFile {
  displayName: string;
  kind: ItemKind;
  mimeType: string;
  sizeBytes: number;
  isDuplicate: boolean;
  existingItemId?: string | null;
}

export interface ImportExclusion {
  displayName: string;
  reason: ExclusionReason;
}

export interface ImportPreview {
  previewId: string;
  sourceLabel: string;
  supportedFiles: ImportPreviewFile[];
  exclusions: ImportExclusion[];
  totalSupportedCount: number;
  totalSupportedBytes: number;
  duplicateCount: number;
  excludedCount: number;
}

export interface JobItemSnapshot {
  jobId: string;
  itemId: string;
  name: string;
  kind: ItemKind;
  sizeBytes: number;
  state: ItemStatus;
  attempts: number;
  detail?: string | null;
  safeErrorCode?: string | null;
}

export interface BatchProgressSnapshot {
  batchId: string;
  createdAt: string;
  cancelled: boolean;
  totalCount: number;
  queuedCount: number;
  processingCount: number;
  readyCount: number;
  partialCount: number;
  failedCount: number;
  cancelledCount: number;
  items: JobItemSnapshot[];
}

export interface CommitImportFailure {
  displayName: string;
  safeErrorCode: string;
  message: string;
}

export interface CommitImportResult {
  batch: BatchProgressSnapshot | null;
  importedItemIds: string[];
  skippedDuplicates: number;
  failures: CommitImportFailure[];
}

export type ThemePreference = "system" | "light" | "dark";
export type OcrLanguagePreference = "eng" | "eng+fil";
export type ConcurrencyProfile = "auto" | "low" | "balanced";

export interface AppSettings {
  theme: ThemePreference;
  ocrLanguage: OcrLanguagePreference;
  concurrencyProfile: ConcurrencyProfile;
  storagePathDisplay: string;
  estimatedStorageBytes: number;
  maxImportFileMb: number;
  showDiagnosticsByDefault: boolean;
  onboardingCompleted: boolean;
  isMockMode: boolean;
}

export interface ExportBackupResult {
  destinationLabel: string;
  itemCount: number;
  fileCount: number;
  archiveSizeBytes: number;
  formatVersion: number;
  unencrypted: boolean;
}

export interface RestoreLibraryResult {
  restoredLibraryLabel: string;
  itemCount: number;
  fileCount: number;
  rebuiltFtsCount: number;
  formatVersion: number;
  warnings: string[];
}

export interface ServiceError {
  code:
    | "NOT_FOUND"
    | "VALIDATION_ERROR"
    | "SIMULATED_ERROR"
    | "UNSUPPORTED_IN_PREVIEW";
  message: string;
}

export type LibrarySortBy = "newest" | "oldest" | "title";

export interface LibraryQuery {
  kind?: ItemKind | "all";
  categoryId?: CategoryId | "all";
  status?: ItemStatus | "all";
  sortBy?: LibrarySortBy;
  limit?: number;
  offset?: number;
}

export interface LibraryQueryResponse {
  items: LibraryItem[];
  totalCount: number;
  hasMore: boolean;
  limit: number;
  offset: number;
}

export interface LibraryCounts {
  totalCount: number;
  categoryCounts: Record<string, number>;
}

export interface ItemPreviewPayload {
  previewKind: "image" | "text" | "document";
  mimeType: string;
  dataUrl?: string | null;
  textExcerpt?: string | null;
  truncated: boolean;
}

export interface ExtractedField {
  field: string;
  value: string;
  sourceRange?: string | null;
  ruleId: string;
  userConfirmed: boolean;
}

export interface OcrAvailability {
  engineAvailable: boolean;
  engineSource: string;
  tessdataAvailable: boolean;
  availableLanguages: string[];
  pdfRasterizerAvailable: boolean;
}

export interface OcrInstallResult {
  installed: boolean;
  alreadyInstalled: boolean;
  message: string;
  availability: OcrAvailability;
}
