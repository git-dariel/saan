import {
  BUILTIN_CATEGORIES,
  SYNTHETIC_ITEMS,
} from "@/lib/fixtures/syntheticItems";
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
  ExportBackupResult,
  ExtractedField,
  ImportPreview,
  ItemPreviewPayload,
  JobItemSnapshot,
  LibraryCounts,
  LibraryItem,
  LibraryQuery,
  LibraryQueryResponse,
  MatchReason,
  OcrAvailability,
  OcrInstallResult,
  RestoreLibraryResult,
  SearchQuery,
  SearchResponse,
  SearchResult,
} from "@/lib/types/domain";

const SIMPLE_SYNONYMS: Record<string, string[]> = {
  resibo: ["receipt"],
  receipt: ["resibo", "invoice"],
  condo: ["apartment"],
  apartment: ["condo", "rent"],
};

function cloneItems(items: LibraryItem[]): LibraryItem[] {
  return items.map((item) => ({ ...item, tags: [...item.tags] }));
}

function buildSnippet(text: string, queryTokens: string[]): string {
  if (!text.trim()) {
    return "No extracted text available. Searchable by title and filename.";
  }
  const lower = text.toLowerCase();
  let matchIndex = -1;
  for (const token of queryTokens) {
    const idx = lower.indexOf(token);
    if (idx !== -1 && (matchIndex === -1 || idx < matchIndex)) {
      matchIndex = idx;
    }
  }
  if (matchIndex === -1 || text.length <= 150) {
    return text.slice(0, 150) + (text.length > 150 ? "…" : "");
  }
  const start = Math.max(0, matchIndex - 45);
  const end = Math.min(text.length, start + 150);
  const prefix = start > 0 ? "…" : "";
  const suffix = end < text.length ? "…" : "";
  return `${prefix}${text.slice(start, end)}${suffix}`;
}

function passesDateFilter(
  importedAt: string,
  dateRange: SearchQuery["filters"]["dateRange"],
): boolean {
  if (!dateRange || dateRange === "all") return true;
  const now = new Date("2026-12-26T00:00:00Z").getTime();
  const itemTime = new Date(importedAt).getTime();
  const diffDays = (now - itemTime) / (1000 * 60 * 60 * 24);
  if (dateRange === "7d") return diffDays <= 7;
  if (dateRange === "30d") return diffDays <= 30;
  if (dateRange === "1y") return diffDays <= 365;
  return true;
}

function summarizeBatch(
  batchId: string,
  createdAt: string,
  cancelled: boolean,
  items: JobItemSnapshot[],
): BatchProgressSnapshot {
  return {
    batchId,
    createdAt,
    cancelled,
    totalCount: items.length,
    queuedCount: items.filter((i) => i.state === "queued").length,
    processingCount: items.filter((i) => i.state === "processing").length,
    readyCount: items.filter((i) => i.state === "ready").length,
    partialCount: items.filter((i) => i.state === "partial").length,
    failedCount: items.filter((i) => i.state === "failed").length,
    cancelledCount: items.filter((i) => i.state === "cancelled").length,
    items: items.map((i) => ({ ...i })),
  };
}

export class MockOrganizerService implements OrganizerService {
  readonly isMockService = true;
  private items: LibraryItem[];
  private previews: Map<string, ImportPreview> = new Map();
  private batches: Map<string, BatchProgressSnapshot> = new Map();
  private listeners: Set<(snapshot: BatchProgressSnapshot) => void> = new Set();
  private settings: AppSettings;
  private nextId = 100;

  constructor(options?: {
    initialItems?: LibraryItem[];
    onboardingCompleted?: boolean;
  }) {
    this.items = cloneItems(options?.initialItems ?? SYNTHETIC_ITEMS);
    this.settings = {
      theme: "system",
      ocrLanguage: "eng",
      concurrencyProfile: "auto",
      storagePathDisplay:
        "%LOCALAPPDATA%\\PersonalInformationOrganizer\\library (mock browser/test mode)",
      estimatedStorageBytes: this.computeTotalBytes(),
      maxImportFileMb: 50,
      showDiagnosticsByDefault: false,
      onboardingCompleted: options?.onboardingCompleted ?? false,
      isMockMode: true,
    };
  }

  private computeTotalBytes(): number {
    return this.items.reduce((sum, item) => sum + item.sizeBytes, 0);
  }

  private emitProgress(snapshot: BatchProgressSnapshot) {
    for (const listener of this.listeners) {
      listener(snapshot);
    }
  }

  getCategories(): CategoryDefinition[] {
    return BUILTIN_CATEGORIES;
  }

  async getLibraryCounts(): Promise<LibraryCounts> {
    const categoryCounts: Record<string, number> = {};
    for (const item of this.items) {
      categoryCounts[item.categoryId] =
        (categoryCounts[item.categoryId] ?? 0) + 1;
    }
    return {
      totalCount: this.items.length,
      categoryCounts,
    };
  }

  async listItems(options?: {
    simulateError?: boolean;
  }): Promise<LibraryItem[]> {
    if (options?.simulateError) {
      throw new Error(
        "Simulated library load error (mock preview). Try reloading.",
      );
    }
    return cloneItems(this.items).sort((a, b) =>
      b.importedAt.localeCompare(a.importedAt),
    );
  }

  async queryLibraryItems(
    query: LibraryQuery,
    options?: { simulateError?: boolean },
  ): Promise<LibraryQueryResponse> {
    if (options?.simulateError) {
      throw new Error("Simulated library load error (mock preview).");
    }
    const limit = query.limit ?? 30;
    const offset = query.offset ?? 0;
    const filtered = this.items.filter((item) => {
      if (query.kind && query.kind !== "all" && item.kind !== query.kind) {
        return false;
      }
      if (
        query.categoryId &&
        query.categoryId !== "all" &&
        item.categoryId !== query.categoryId
      ) {
        return false;
      }
      if (
        query.status &&
        query.status !== "all" &&
        item.status !== query.status
      ) {
        return false;
      }
      return true;
    });
    const sorted = cloneItems(filtered).sort((a, b) => {
      if (query.sortBy === "oldest") {
        return a.importedAt.localeCompare(b.importedAt);
      }
      if (query.sortBy === "title") {
        return a.displayTitle.localeCompare(b.displayTitle);
      }
      return b.importedAt.localeCompare(a.importedAt);
    });
    const page = sorted.slice(offset, offset + limit);
    return {
      items: page,
      totalCount: sorted.length,
      hasMore: offset + page.length < sorted.length,
      limit,
      offset,
    };
  }

  async getItem(id: string): Promise<LibraryItem | null> {
    const found = this.items.find((item) => item.id === id);
    return found ? { ...found, tags: [...found.tags] } : null;
  }

  async getItemPreview(id: string): Promise<ItemPreviewPayload> {
    const found = this.items.find((item) => item.id === id);
    if (!found) throw new Error("Item not found.");
    if (found.kind === "image") {
      return {
        previewKind: "image",
        mimeType: "image/png",
        dataUrl:
          "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
        textExcerpt: null,
        truncated: false,
      };
    }
    if (found.kind === "pdf" || found.kind === "docx") {
      return {
        previewKind: "document",
        mimeType: found.mimeType,
        dataUrl: null,
        textExcerpt: null,
        truncated: false,
      };
    }
    return {
      previewKind: "text",
      mimeType: found.mimeType,
      dataUrl: null,
      textExcerpt: found.extractedText,
      truncated: false,
    };
  }

  async getItemExtractedFields(id: string): Promise<ExtractedField[]> {
    const found = this.items.find((item) => item.id === id);
    if (!found) return [];
    const fields: ExtractedField[] = [];
    if (found.extractedText.includes("PHP 42,500.00")) {
      fields.push({
        field: "currency_amount",
        value: "PHP 42,500.00",
        sourceRange: "75..88",
        ruleId: "rule_field_currency_v1",
        userConfirmed: false,
      });
    }
    return fields;
  }

  async rebuildSearchIndex(): Promise<number> {
    return this.items.length;
  }

  async searchItems(
    query: SearchQuery,
    options?: { simulateError?: boolean },
  ): Promise<SearchResponse> {
    if (options?.simulateError) {
      throw new Error("Simulated search error (mock preview).");
    }

    const limit = query.limit ?? 25;
    const offset = query.offset ?? 0;

    const filtered = this.items.filter((item) => {
      if (
        query.filters.kind &&
        query.filters.kind !== "all" &&
        item.kind !== query.filters.kind
      ) {
        return false;
      }
      if (
        query.filters.categoryId &&
        query.filters.categoryId !== "all" &&
        item.categoryId !== query.filters.categoryId
      ) {
        return false;
      }
      return passesDateFilter(item.importedAt, query.filters.dateRange);
    });

    const trimmed = query.text.trim().toLowerCase();
    if (!trimmed) {
      const sorted = filtered
        .sort((a, b) => b.importedAt.localeCompare(a.importedAt))
        .map((item) => ({
          item: { ...item, tags: [...item.tags] },
          snippet: buildSnippet(item.extractedText, []),
          matchReasons: [] as MatchReason[],
          score: 0,
        }));
      const page = sorted.slice(offset, offset + limit);
      return {
        results: page,
        totalCount: sorted.length,
        hasMore: offset + page.length < sorted.length,
        limit,
        offset,
        guidance: null,
      };
    }

    const rawTokens = trimmed
      .replace(/["']/g, " ")
      .split(/\s+/)
      .filter(Boolean);
    const expandedTokens = new Set<string>(rawTokens);
    for (const token of rawTokens) {
      const syns = SIMPLE_SYNONYMS[token];
      if (syns) {
        for (const s of syns) expandedTokens.add(s);
      }
    }
    const tokenList = Array.from(expandedTokens);

    const results: SearchResult[] = [];
    for (const item of filtered) {
      const titleLower = item.displayTitle.toLowerCase();
      const nameLower = item.originalName.toLowerCase();
      const textLower = item.extractedText.toLowerCase();
      const catLabel =
        BUILTIN_CATEGORIES.find(
          (c) => c.id === item.categoryId,
        )?.label.toLowerCase() ?? "";
      const tagsLower = item.tags.map((t) => t.toLowerCase());

      let score = 0;
      const reasons = new Set<MatchReason>();

      for (const token of tokenList) {
        if (titleLower.includes(token)) {
          score += 5;
          reasons.add("Matched title");
        }
        if (nameLower.includes(token)) {
          score += 4;
          reasons.add("Matched filename");
        }
        if (textLower.includes(token)) {
          score += 3;
          reasons.add("Matched document text");
        }
        if (catLabel.includes(token)) {
          score += 2;
          reasons.add("Matched category");
        }
        if (tagsLower.some((t) => t.includes(token))) {
          score += 2;
          reasons.add("Matched tag");
        }
      }

      if (score > 0) {
        results.push({
          item: { ...item, tags: [...item.tags] },
          snippet: buildSnippet(item.extractedText, tokenList),
          matchReasons: Array.from(reasons),
          score,
        });
      }
    }

    const ordered = results.sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      return a.item.id.localeCompare(b.item.id);
    });
    const page = ordered.slice(offset, offset + limit);
    return {
      results: page,
      totalCount: ordered.length,
      hasMore: offset + page.length < ordered.length,
      limit,
      offset,
      guidance:
        page.length === 0
          ? "No matches found. Try simpler keywords or clear active filters."
          : null,
    };
  }

  async updateItemTitle(
    id: string,
    displayTitle: string,
  ): Promise<LibraryItem> {
    const clean = displayTitle.trim();
    if (!clean) {
      throw new Error("Display title cannot be empty.");
    }
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
    target.displayTitle = clean;
    return { ...target, tags: [...target.tags] };
  }

  async updateItemCategory(
    id: string,
    categoryId: CategoryId,
  ): Promise<LibraryItem> {
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
    target.categoryId = categoryId;
    target.categoryOverridden = true;
    return { ...target, tags: [...target.tags] };
  }

  async addItemTag(id: string, tag: string): Promise<LibraryItem> {
    const clean = tag.trim();
    if (!clean) throw new Error("Tag cannot be empty.");
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
    if (!target.tags.some((t) => t.toLowerCase() === clean.toLowerCase())) {
      target.tags = [...target.tags, clean];
    }
    return { ...target, tags: [...target.tags] };
  }

  async removeItemTag(id: string, tag: string): Promise<LibraryItem> {
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
    target.tags = target.tags.filter(
      (t) => t.toLowerCase() !== tag.toLowerCase(),
    );
    return { ...target, tags: [...target.tags] };
  }

  async reprocessItem(id: string): Promise<string> {
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
    target.status = "ready";
    target.statusNote = undefined;
    return `reprocess-${++this.nextId}`;
  }

  async reprocessIncompleteItems(): Promise<BatchProgressSnapshot | null> {
    const targets = this.items.filter(
      (item) => item.status === "partial" || item.status === "failed",
    );
    if (targets.length === 0) return null;
    for (const item of targets) {
      item.status = "ready";
      item.statusNote = undefined;
    }
    const batch: BatchProgressSnapshot = {
      batchId: `reprocess-batch-${++this.nextId}`,
      createdAt: new Date().toISOString(),
      cancelled: false,
      totalCount: targets.length,
      queuedCount: 0,
      processingCount: 0,
      readyCount: targets.length,
      partialCount: 0,
      failedCount: 0,
      cancelledCount: 0,
      items: targets.map((item) => ({
        jobId: `job-${item.id}`,
        itemId: item.id,
        name: item.originalName,
        kind: item.kind,
        sizeBytes: item.sizeBytes,
        state: "ready",
        attempts: 1,
      })),
    };
    this.batches.set(batch.batchId, batch);
    this.emitProgress(batch);
    return batch;
  }

  async openItemWithOs(id: string): Promise<void> {
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
  }

  async exportItemCopy(id: string): Promise<number | null> {
    const target = this.items.find((item) => item.id === id);
    if (!target) throw new Error("Item not found.");
    return target.sizeBytes;
  }

  private mockOcrInstalled = false;

  async getOcrStatus(): Promise<OcrAvailability> {
    return {
      engineAvailable: this.mockOcrInstalled,
      engineSource: this.mockOcrInstalled ? "windows-system" : "mock-test-mode",
      tessdataAvailable: this.mockOcrInstalled,
      availableLanguages: this.mockOcrInstalled ? ["eng"] : [],
      pdfRasterizerAvailable: false,
    };
  }

  async installTesseractOcr(): Promise<OcrInstallResult> {
    const wasInstalled = this.mockOcrInstalled;
    this.mockOcrInstalled = true;
    const availability = await this.getOcrStatus();
    return {
      installed: true,
      alreadyInstalled: wasInstalled,
      message: wasInstalled
        ? "Local Tesseract OCR is already installed and ready for offline image reading."
        : "Local Tesseract OCR installed successfully. Images and screenshots can now be read offline.",
      availability,
    };
  }

  async removeItem(id: string): Promise<void> {
    this.items = this.items.filter((item) => item.id !== id);
    this.settings.estimatedStorageBytes = this.computeTotalBytes();
  }

  async createNoteOrUrl(input: CreateNoteOrUrlInput): Promise<LibraryItem> {
    const content = input.content.trim();
    if (!content) {
      throw new Error("Please enter text or a URL before saving.");
    }
    const id = `syn-${++this.nextId}`;
    const defaultTitle =
      input.title?.trim() ||
      (input.kind === "url"
        ? content.slice(0, 60)
        : content.split("\n")[0]?.slice(0, 60) || "Untitled note");

    const item: LibraryItem = {
      id,
      displayTitle: defaultTitle,
      originalName: input.kind === "url" ? "Saved link" : "Quick note",
      kind: input.kind,
      mimeType: input.kind === "url" ? "text/uri-list" : "text/plain",
      sizeBytes: new TextEncoder().encode(content).length,
      importedAt: new Date().toISOString(),
      categoryId: input.kind === "url" ? "links" : "notes",
      categoryOverridden: false,
      status: "ready",
      extractedText: content,
      tags: input.kind === "url" ? ["link"] : ["note"],
      sourceLabel:
        input.kind === "url"
          ? "Pasted URL (text only — not fetched)"
          : "Pasted note (preview memory only)",
      isMockData: true,
    };

    this.items = [item, ...this.items];
    this.settings.estimatedStorageBytes = this.computeTotalBytes();
    return { ...item, tags: [...item.tags] };
  }

  async pickAndPreviewFiles(): Promise<ImportPreview | null> {
    const previewId = `preview-${++this.nextId}`;
    const preview: ImportPreview = {
      previewId,
      sourceLabel: "Selected files (mock)",
      supportedFiles: [
        {
          displayName: "Grocery_Receipt_Dec2026.png",
          kind: "image",
          mimeType: "image/png",
          sizeBytes: 312_000,
          isDuplicate: false,
        },
        {
          displayName: "Study_Guide.txt",
          kind: "text",
          mimeType: "text/plain",
          sizeBytes: 8_400,
          isDuplicate: false,
        },
      ],
      exclusions: [],
      totalSupportedCount: 2,
      totalSupportedBytes: 320_400,
      duplicateCount: 0,
      excludedCount: 0,
    };
    this.previews.set(previewId, preview);
    return preview;
  }

  async pickAndPreviewFolder(): Promise<ImportPreview | null> {
    const previewId = `preview-${++this.nextId}`;
    const preview: ImportPreview = {
      previewId,
      sourceLabel: "Folder: Sample_Inbox (mock)",
      supportedFiles: [
        {
          displayName: "Grocery_Receipt_Dec2026.png",
          kind: "image",
          mimeType: "image/png",
          sizeBytes: 312_000,
          isDuplicate: false,
        },
        {
          displayName: "Warranty_Card_Scan.pdf",
          kind: "pdf",
          mimeType: "application/pdf",
          sizeBytes: 540_000,
          isDuplicate: false,
        },
        {
          displayName: "Locked_Tax_Form.pdf",
          kind: "pdf",
          mimeType: "application/pdf",
          sizeBytes: 180_000,
          isDuplicate: false,
        },
        {
          displayName: "IMG_2026_1104_receipt.png",
          kind: "image",
          mimeType: "image/png",
          sizeBytes: 428_900,
          isDuplicate: true,
          existingItemId: "syn-001",
        },
      ],
      exclusions: [
        { displayName: "archive.exe", reason: "unsupported_type" },
        { displayName: "shortcut_link", reason: "symlink_skipped" },
      ],
      totalSupportedCount: 4,
      totalSupportedBytes: 1_460_900,
      duplicateCount: 1,
      excludedCount: 2,
    };
    this.previews.set(previewId, preview);
    return preview;
  }

  async discardImportPreview(previewId: string): Promise<void> {
    this.previews.delete(previewId);
  }

  async commitImportPreview(previewId: string): Promise<CommitImportResult> {
    const preview = this.previews.get(previewId);
    if (!preview) {
      throw new Error("Import preview expired or not found.");
    }
    this.previews.delete(previewId);

    const actionable = preview.supportedFiles.filter((f) => !f.isDuplicate);
    const skippedDuplicates = preview.supportedFiles.length - actionable.length;
    const batchId = `batch-${++this.nextId}`;
    const createdAt = new Date().toISOString();
    const jobItems: JobItemSnapshot[] = [];
    const importedItemIds: string[] = [];

    for (const file of actionable) {
      const itemId = `syn-${++this.nextId}`;
      const jobId = `job-${++this.nextId}`;
      const isSimulatedFailure = file.displayName
        .toLowerCase()
        .includes("locked");
      const state = isSimulatedFailure
        ? "failed"
        : file.kind === "text"
          ? "ready"
          : "partial";
      const detail = isSimulatedFailure
        ? "File signature or lock error; searchable by filename."
        : file.kind === "text"
          ? "UTF-8 text indexed."
          : "Managed copy saved; full OCR arrives in Phase 05.";

      const item: LibraryItem = {
        id: itemId,
        displayTitle: file.displayName
          .replace(/\.[^.]+$/, "")
          .replace(/[_-]+/g, " "),
        originalName: file.displayName,
        kind: file.kind,
        mimeType: file.mimeType,
        sizeBytes: file.sizeBytes,
        importedAt: createdAt,
        categoryId: "uncategorized",
        categoryOverridden: false,
        status: state,
        statusNote: detail,
        extractedText:
          state === "ready"
            ? `Synthetic text content for ${file.displayName}.`
            : "",
        tags: [],
        sourceLabel: preview.sourceLabel,
        diagnosticCode: isSimulatedFailure
          ? "INVALID_FILE_SIGNATURE"
          : undefined,
        isMockData: true,
      };
      this.items = [item, ...this.items];
      importedItemIds.push(itemId);
      jobItems.push({
        jobId,
        itemId,
        name: file.displayName,
        kind: file.kind,
        sizeBytes: file.sizeBytes,
        state,
        attempts: 1,
        detail,
        safeErrorCode: isSimulatedFailure ? "INVALID_FILE_SIGNATURE" : null,
      });
    }

    this.settings.estimatedStorageBytes = this.computeTotalBytes();
    const batch = summarizeBatch(batchId, createdAt, false, jobItems);
    this.batches.set(batchId, batch);
    this.emitProgress(batch);

    return {
      batch,
      importedItemIds,
      skippedDuplicates,
      failures: [],
    };
  }

  async cancelImportBatch(batchId: string): Promise<BatchProgressSnapshot> {
    const existing = this.batches.get(batchId);
    if (!existing) throw new Error("Import batch not found.");
    const updatedItems = existing.items.map((item) =>
      item.state === "queued" || item.state === "processing"
        ? {
            ...item,
            state: "cancelled" as const,
            detail: "Cancelled by user.",
          }
        : item,
    );
    const updated = summarizeBatch(
      existing.batchId,
      existing.createdAt,
      true,
      updatedItems,
    );
    this.batches.set(batchId, updated);
    this.emitProgress(updated);
    return updated;
  }

  async retryImportBatch(batchId: string): Promise<BatchProgressSnapshot> {
    const existing = this.batches.get(batchId);
    if (!existing) throw new Error("Import batch not found.");
    const updatedItems = existing.items.map((item) =>
      item.state === "failed" || item.state === "cancelled"
        ? {
            ...item,
            state: "ready" as const,
            attempts: item.attempts + 1,
            detail: "Retry succeeded.",
            safeErrorCode: null,
          }
        : item,
    );
    const updated = summarizeBatch(
      existing.batchId,
      existing.createdAt,
      false,
      updatedItems,
    );
    this.batches.set(batchId, updated);
    this.emitProgress(updated);
    return updated;
  }

  async listRecentImportBatches(): Promise<BatchProgressSnapshot[]> {
    return Array.from(this.batches.values()).reverse();
  }

  async subscribeBatchProgress(
    listener: (snapshot: BatchProgressSnapshot) => void,
  ): Promise<() => void> {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  async getSettings(): Promise<AppSettings> {
    return {
      ...this.settings,
      estimatedStorageBytes: this.computeTotalBytes(),
    };
  }

  async updateSettings(patch: Partial<AppSettings>): Promise<AppSettings> {
    this.settings = {
      ...this.settings,
      ...patch,
      isMockMode: true,
    };
    return this.getSettings();
  }

  async exportPortableBackup(): Promise<ExportBackupResult | null> {
    return {
      destinationLabel: "saan-backup-v1.zip",
      itemCount: this.items.length,
      fileCount: this.items.filter((i) => i.kind !== "note" && i.kind !== "url")
        .length,
      archiveSizeBytes: this.computeTotalBytes(),
      formatVersion: 1,
      unencrypted: true,
    };
  }

  async restorePortableBackup(): Promise<RestoreLibraryResult | null> {
    return {
      restoredLibraryLabel: "restored-library-sample01",
      itemCount: Math.max(3, this.items.length),
      fileCount: 2,
      rebuiltFtsCount: Math.max(3, this.items.length),
      formatVersion: 1,
      warnings: [],
    };
  }

  async cancelActiveBackup(): Promise<void> {
    // No-op in synchronous mock.
  }

  async resetDemoLibrary(mode: "populated" | "empty"): Promise<LibraryItem[]> {
    this.items = mode === "populated" ? cloneItems(SYNTHETIC_ITEMS) : [];
    this.settings.estimatedStorageBytes = this.computeTotalBytes();
    return this.listItems();
  }
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}
