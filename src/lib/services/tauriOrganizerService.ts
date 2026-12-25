import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { BUILTIN_CATEGORIES } from "@/lib/categories";
import type {
  CreateNoteOrUrlInput,
  OrganizerService,
} from "@/lib/services/organizerService";
import type {
  AppSettings,
  BatchProgressSnapshot,
  CategoryDefinition,
  CategoryId,
  CommitImportResult,
  ConcurrencyProfile,
  ExportBackupResult,
  ExtractedField,
  ImportPreview,
  ItemKind,
  ItemPreviewPayload,
  ItemStatus,
  LibraryCounts,
  LibraryItem,
  LibraryQuery,
  LibraryQueryResponse,
  MatchReason,
  OcrAvailability,
  OcrInstallResult,
  OcrLanguagePreference,
  RestoreLibraryResult,
  SearchQuery,
  SearchResponse,
  ThemePreference,
} from "@/lib/types/domain";

interface BackendItemTag {
  label: string;
  origin: "rule" | "manual";
}

interface BackendLibraryItem {
  id: string;
  displayTitle: string;
  originalName: string;
  kind: ItemKind;
  mimeType: string;
  managedRelpath: string | null;
  sizeBytes: number;
  sha256: string | null;
  sourceLabel: string | null;
  importedAt: string;
  originalModifiedAt: string | null;
  categoryId: CategoryId;
  categoryOverridden: boolean;
  titleOverridden: boolean;
  status: ItemStatus;
  statusNote: string | null;
  diagnosticCode: string | null;
  extractedText: string;
  extractionVersion: number;
  tags: BackendItemTag[];
}

interface BackendLibraryQueryResponse {
  items: BackendLibraryItem[];
  totalCount: number;
  hasMore: boolean;
  limit: number;
  offset: number;
}

interface BackendSettings {
  schemaVersion: number;
  theme: ThemePreference;
  ocrLanguage: OcrLanguagePreference;
  maxImportFileMb: number;
  onboardingCompleted: boolean;
  concurrencyProfile: ConcurrencyProfile;
}

interface BackendStorageSummary {
  itemCount: number;
  managedFileCount: number;
  totalSizeBytes: number;
  fts5Available: boolean;
  schemaVersion: number;
  categoryCounts: Record<string, number>;
}

interface BackendSearchResultItem {
  item: BackendLibraryItem;
  snippet: string;
  matchReasons: MatchReason[];
  score: number;
}

interface BackendSearchResponse {
  results: BackendSearchResultItem[];
  totalCount: number;
  hasMore: boolean;
  limit: number;
  offset: number;
  guidance: string | null;
  elapsedMs: number;
}

function mapItem(raw: BackendLibraryItem): LibraryItem {
  return {
    id: raw.id,
    displayTitle: raw.displayTitle,
    originalName: raw.originalName,
    kind: raw.kind,
    mimeType: raw.mimeType,
    sizeBytes: raw.sizeBytes,
    importedAt: raw.importedAt,
    categoryId: raw.categoryId,
    categoryOverridden: raw.categoryOverridden,
    status: raw.status,
    statusNote: raw.statusNote ?? undefined,
    extractedText: raw.extractedText,
    tags: raw.tags.map((t) => t.label),
    sourceLabel: raw.sourceLabel ?? undefined,
    diagnosticCode: raw.diagnosticCode ?? undefined,
    isMockData: false,
  };
}

function extractErrorMessage(err: unknown): Error {
  if (err instanceof Error) return err;
  if (
    typeof err === "object" &&
    err !== null &&
    "message" in err &&
    typeof (err as { message: unknown }).message === "string"
  ) {
    return new Error((err as { message: string }).message);
  }
  return new Error(String(err));
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Production Tauri IPC service backed entirely by local SQLite, managed copies,
 * native OS dialogs/opener, extraction/OCR workers, and SQLite FTS5 search.
 */
export class TauriOrganizerService implements OrganizerService {
  readonly isMockService = false;

  getCategories(): CategoryDefinition[] {
    return BUILTIN_CATEGORIES;
  }

  async getLibraryCounts(): Promise<LibraryCounts> {
    try {
      const summary = await invoke<BackendStorageSummary>(
        "get_storage_summary",
      );
      return {
        totalCount: summary.itemCount,
        categoryCounts: summary.categoryCounts ?? {},
      };
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async listItems(): Promise<LibraryItem[]> {
    try {
      const raw = await invoke<BackendLibraryItem[]>("list_items", {
        limit: 200,
      });
      return raw.map(mapItem);
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async queryLibraryItems(query: LibraryQuery): Promise<LibraryQueryResponse> {
    try {
      const raw = await invoke<BackendLibraryQueryResponse>(
        "query_library_items",
        {
          request: {
            kind: query.kind && query.kind !== "all" ? query.kind : null,
            categoryId:
              query.categoryId && query.categoryId !== "all"
                ? query.categoryId
                : null,
            status:
              query.status && query.status !== "all" ? query.status : null,
            sortBy: query.sortBy ?? "newest",
            limit: query.limit ?? 30,
            offset: query.offset ?? 0,
          },
        },
      );
      return {
        items: raw.items.map(mapItem),
        totalCount: raw.totalCount,
        hasMore: raw.hasMore,
        limit: raw.limit,
        offset: raw.offset,
      };
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async getItem(id: string): Promise<LibraryItem | null> {
    try {
      const raw = await invoke<BackendLibraryItem | null>("get_item", {
        itemId: id,
      });
      return raw ? mapItem(raw) : null;
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async getItemPreview(id: string): Promise<ItemPreviewPayload> {
    try {
      return await invoke<ItemPreviewPayload>("get_item_preview", {
        itemId: id,
      });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async getItemExtractedFields(id: string): Promise<ExtractedField[]> {
    try {
      return await invoke<ExtractedField[]>("get_item_extracted_fields", {
        itemId: id,
      });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async searchItems(query: SearchQuery): Promise<SearchResponse> {
    try {
      const raw = await invoke<BackendSearchResponse>("search_items", {
        request: {
          text: query.text,
          filters: {
            kind:
              query.filters.kind && query.filters.kind !== "all"
                ? query.filters.kind
                : null,
            categoryId:
              query.filters.categoryId && query.filters.categoryId !== "all"
                ? query.filters.categoryId
                : null,
            dateRange: query.filters.dateRange ?? "all",
            maxAmount: query.filters.maxAmount ?? null,
            minAmount: query.filters.minAmount ?? null,
          },
          limit: query.limit ?? 25,
          offset: query.offset ?? 0,
        },
      });
      return {
        results: raw.results.map((r) => ({
          item: mapItem(r.item),
          snippet: r.snippet,
          matchReasons: r.matchReasons,
          score: r.score,
        })),
        totalCount: raw.totalCount,
        hasMore: raw.hasMore,
        limit: raw.limit,
        offset: raw.offset,
        guidance: raw.guidance,
        elapsedMs: raw.elapsedMs,
      };
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async rebuildSearchIndex(): Promise<number> {
    try {
      return await invoke<number>("rebuild_search_index");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async updateItemTitle(
    id: string,
    displayTitle: string,
  ): Promise<LibraryItem> {
    try {
      const raw = await invoke<BackendLibraryItem>("update_item_title", {
        itemId: id,
        displayTitle,
      });
      return mapItem(raw);
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async updateItemCategory(
    id: string,
    categoryId: CategoryId,
  ): Promise<LibraryItem> {
    try {
      const raw = await invoke<BackendLibraryItem>("update_item_category", {
        itemId: id,
        categoryId,
      });
      return mapItem(raw);
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async addItemTag(id: string, tag: string): Promise<LibraryItem> {
    try {
      const raw = await invoke<BackendLibraryItem>("add_item_tag", {
        itemId: id,
        tag,
      });
      return mapItem(raw);
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async removeItemTag(id: string, tag: string): Promise<LibraryItem> {
    try {
      const raw = await invoke<BackendLibraryItem>("remove_item_tag", {
        itemId: id,
        tag,
      });
      return mapItem(raw);
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async reprocessItem(id: string): Promise<string> {
    try {
      return await invoke<string>("reprocess_item", { itemId: id });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async reprocessIncompleteItems(): Promise<BatchProgressSnapshot | null> {
    try {
      return await invoke<BatchProgressSnapshot | null>(
        "reprocess_incomplete_items",
      );
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async openItemWithOs(id: string): Promise<void> {
    try {
      await invoke("open_item_with_os", { itemId: id });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async exportItemCopy(id: string): Promise<number | null> {
    try {
      return await invoke<number | null>("export_item_copy", { itemId: id });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async removeItem(id: string): Promise<void> {
    try {
      await invoke("remove_item", { itemId: id });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async createNoteOrUrl(input: CreateNoteOrUrlInput): Promise<LibraryItem> {
    try {
      const raw = await invoke<BackendLibraryItem>("create_inline_item", {
        request: {
          kind: input.kind,
          title: input.title?.trim() || null,
          content: input.content,
        },
      });
      return mapItem(raw);
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async pickAndPreviewFiles(): Promise<ImportPreview | null> {
    try {
      return await invoke<ImportPreview | null>("pick_and_preview_files");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async pickAndPreviewFolder(): Promise<ImportPreview | null> {
    try {
      return await invoke<ImportPreview | null>("pick_and_preview_folder");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async discardImportPreview(previewId: string): Promise<void> {
    try {
      await invoke("discard_import_preview", { previewId });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async commitImportPreview(previewId: string): Promise<CommitImportResult> {
    try {
      return await invoke<CommitImportResult>("commit_import_preview", {
        previewId,
        duplicatePolicy: "skip",
      });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async cancelImportBatch(batchId: string): Promise<BatchProgressSnapshot> {
    try {
      return await invoke<BatchProgressSnapshot>("cancel_import_batch", {
        batchId,
      });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async retryImportBatch(batchId: string): Promise<BatchProgressSnapshot> {
    try {
      return await invoke<BatchProgressSnapshot>("retry_import_batch", {
        batchId,
      });
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async listRecentImportBatches(): Promise<BatchProgressSnapshot[]> {
    try {
      return await invoke<BatchProgressSnapshot[]>(
        "list_recent_import_batches",
        { limit: 10 },
      );
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async subscribeBatchProgress(
    listener: (snapshot: BatchProgressSnapshot) => void,
  ): Promise<() => void> {
    const unlisten = await listen<BatchProgressSnapshot>(
      "import-batch-progress",
      (event) => listener(event.payload),
    );
    return unlisten;
  }

  async getOcrStatus(): Promise<OcrAvailability> {
    try {
      return await invoke<OcrAvailability>("get_ocr_status");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async installTesseractOcr(): Promise<OcrInstallResult> {
    try {
      return await invoke<OcrInstallResult>("install_tesseract_ocr");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async getSettings(): Promise<AppSettings> {
    try {
      const [settings, summary] = await Promise.all([
        invoke<BackendSettings>("get_settings"),
        invoke<BackendStorageSummary>("get_storage_summary"),
      ]);
      return {
        theme: settings.theme,
        ocrLanguage: settings.ocrLanguage,
        concurrencyProfile: settings.concurrencyProfile ?? "auto",
        storagePathDisplay:
          "App-managed local library directory (OS user-private app data)",
        estimatedStorageBytes: summary.totalSizeBytes,
        maxImportFileMb: settings.maxImportFileMb,
        showDiagnosticsByDefault: false,
        onboardingCompleted: settings.onboardingCompleted,
        isMockMode: false,
      };
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async updateSettings(patch: Partial<AppSettings>): Promise<AppSettings> {
    try {
      await invoke<BackendSettings>("update_settings", {
        request: {
          theme: patch.theme ?? null,
          ocrLanguage: patch.ocrLanguage ?? null,
          maxImportFileMb: patch.maxImportFileMb ?? null,
          onboardingCompleted: patch.onboardingCompleted ?? null,
          concurrencyProfile: patch.concurrencyProfile ?? null,
        },
      });
      return this.getSettings();
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async exportPortableBackup(): Promise<ExportBackupResult | null> {
    try {
      return await invoke<ExportBackupResult | null>("export_portable_backup");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async restorePortableBackup(): Promise<RestoreLibraryResult | null> {
    try {
      return await invoke<RestoreLibraryResult | null>(
        "restore_portable_backup",
      );
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async cancelActiveBackup(): Promise<void> {
    try {
      await invoke("cancel_active_backup");
    } catch (err) {
      throw extractErrorMessage(err);
    }
  }

  async resetDemoLibrary(): Promise<LibraryItem[]> {
    return this.listItems();
  }
}
