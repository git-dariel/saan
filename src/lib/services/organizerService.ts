import type {
  AppSettings,
  BatchProgressSnapshot,
  CategoryDefinition,
  CategoryId,
  CommitImportResult,
  ExportBackupResult,
  ExtractedField,
  ImportPreview,
  ItemPreviewPayload,
  LibraryCounts,
  LibraryItem,
  LibraryQuery,
  LibraryQueryResponse,
  OcrAvailability,
  OcrInstallResult,
  RestoreLibraryResult,
  SearchQuery,
  SearchResponse,
} from "@/lib/types/domain";

export interface CreateNoteOrUrlInput {
  kind: "note" | "url";
  title?: string;
  content: string;
}

/**
 * Typed frontend service boundary.
 * Production desktop builds use `TauriOrganizerService` exclusively.
 * Automated Vitest tests inject `MockOrganizerService` explicitly.
 */
export interface OrganizerService {
  readonly isMockService: boolean;
  getCategories(): CategoryDefinition[];
  getLibraryCounts(): Promise<LibraryCounts>;
  listItems(options?: { simulateError?: boolean }): Promise<LibraryItem[]>;
  queryLibraryItems(
    query: LibraryQuery,
    options?: { simulateError?: boolean },
  ): Promise<LibraryQueryResponse>;
  getItem(id: string): Promise<LibraryItem | null>;
  getItemPreview(id: string): Promise<ItemPreviewPayload>;
  getItemExtractedFields(id: string): Promise<ExtractedField[]>;
  searchItems(
    query: SearchQuery,
    options?: { simulateError?: boolean },
  ): Promise<SearchResponse>;
  rebuildSearchIndex(): Promise<number>;
  updateItemTitle(id: string, displayTitle: string): Promise<LibraryItem>;
  updateItemCategory(id: string, categoryId: CategoryId): Promise<LibraryItem>;
  addItemTag(id: string, tag: string): Promise<LibraryItem>;
  removeItemTag(id: string, tag: string): Promise<LibraryItem>;
  reprocessItem(id: string): Promise<string>;
  reprocessIncompleteItems(): Promise<BatchProgressSnapshot | null>;
  openItemWithOs(id: string): Promise<void>;
  exportItemCopy(id: string): Promise<number | null>;
  removeItem(id: string): Promise<void>;
  createNoteOrUrl(input: CreateNoteOrUrlInput): Promise<LibraryItem>;
  pickAndPreviewFiles(): Promise<ImportPreview | null>;
  pickAndPreviewFolder(): Promise<ImportPreview | null>;
  discardImportPreview(previewId: string): Promise<void>;
  commitImportPreview(previewId: string): Promise<CommitImportResult>;
  cancelImportBatch(batchId: string): Promise<BatchProgressSnapshot>;
  retryImportBatch(batchId: string): Promise<BatchProgressSnapshot>;
  listRecentImportBatches(): Promise<BatchProgressSnapshot[]>;
  subscribeBatchProgress(
    listener: (snapshot: BatchProgressSnapshot) => void,
  ): Promise<() => void>;
  getOcrStatus(): Promise<OcrAvailability>;
  installTesseractOcr(): Promise<OcrInstallResult>;
  getSettings(): Promise<AppSettings>;
  updateSettings(patch: Partial<AppSettings>): Promise<AppSettings>;
  exportPortableBackup(): Promise<ExportBackupResult | null>;
  restorePortableBackup(): Promise<RestoreLibraryResult | null>;
  cancelActiveBackup(): Promise<void>;
  resetDemoLibrary(mode: "populated" | "empty"): Promise<LibraryItem[]>;
}
