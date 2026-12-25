import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  FolderOpen,
  LayoutGrid,
  List,
  Plus,
  RefreshCw,
  RotateCcw,
  XCircle,
} from "lucide-react";
import { ItemKindIcon, StatusBadge } from "@/components/ItemMeta";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Select } from "@/components/ui/Select";
import { formatShortDate, itemKindLabel } from "@/lib/formatters";
import type { OrganizerService } from "@/lib/services/organizerService";
import type {
  BatchProgressSnapshot,
  CategoryDefinition,
  CategoryId,
  ItemKind,
  ItemStatus,
  LibraryItem,
  LibrarySortBy,
  OcrAvailability,
} from "@/lib/types/domain";

const PAGE_SIZE = 30;

export interface LibraryScreenProps {
  service: OrganizerService;
  categories: CategoryDefinition[];
  initialCategory?: CategoryId | "all";
  refreshSignal: number;
  simulateError?: boolean;
  onClearSimulateError?: () => void;
  onOpenAdd: () => void;
  activeBatch?: BatchProgressSnapshot | null;
  isStartingReprocess?: boolean;
  onStartReprocessIncomplete?: () => Promise<BatchProgressSnapshot | null>;
  onCancelBatch?: () => Promise<void>;
  onDismissBatch?: () => void;
  onSelectItem: (itemId: string) => void;
}

export function LibraryScreen({
  service,
  categories,
  initialCategory = "all",
  refreshSignal,
  simulateError = false,
  onClearSimulateError,
  onOpenAdd,
  activeBatch = null,
  isStartingReprocess = false,
  onStartReprocessIncomplete,
  onCancelBatch,
  onDismissBatch,
  onSelectItem,
}: LibraryScreenProps) {
  const seqRef = useRef(0);

  const [kindFilter, setKindFilter] = useState<ItemKind | "all">("all");
  const [categoryFilter, setCategoryFilter] = useState<CategoryId | "all">(
    initialCategory,
  );
  const [statusFilter, setStatusFilter] = useState<ItemStatus | "all">("all");
  const [sortBy, setSortBy] = useState<LibrarySortBy>("newest");
  const [layout, setLayout] = useState<"list" | "grid">("list");

  const [items, setItems] = useState<LibraryItem[]>([]);
  const [totalCount, setTotalCount] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [isLoading, setIsLoading] = useState(true);
  const [isLoadingMore, setIsLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [ocrStatus, setOcrStatus] = useState<OcrAvailability | null>(null);

  const hasActiveFilters =
    kindFilter !== "all" || categoryFilter !== "all" || statusFilter !== "all";

  const loadPage = useCallback(
    async (offset: number, append: boolean, forceError = false) => {
      const seq = ++seqRef.current;
      if (append) {
        setIsLoadingMore(true);
      } else {
        setIsLoading(true);
      }
      setError(null);
      try {
        const resp = await service.queryLibraryItems(
          {
            kind: kindFilter,
            categoryId: categoryFilter,
            status: statusFilter,
            sortBy,
            limit: PAGE_SIZE,
            offset,
          },
          { simulateError: forceError },
        );
        if (seqRef.current !== seq) return;
        setItems((prev) => (append ? [...prev, ...resp.items] : resp.items));
        setTotalCount(resp.totalCount);
        setHasMore(resp.hasMore);
      } catch (err) {
        if (seqRef.current !== seq) return;
        setError(
          err instanceof Error ? err.message : "Could not load library.",
        );
      } finally {
        if (seqRef.current === seq) {
          setIsLoading(false);
          setIsLoadingMore(false);
        }
      }
    },
    [service, kindFilter, categoryFilter, statusFilter, sortBy],
  );

  useEffect(() => {
    void loadPage(0, false, simulateError);
  }, [loadPage, refreshSignal, simulateError]);

  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const status = await service.getOcrStatus();
        if (active) setOcrStatus(status);
      } catch {
        // Non-fatal.
      }
    })();
    return () => {
      active = false;
    };
  }, [service]);

  const handleReprocessIncomplete = async () => {
    try {
      if (onStartReprocessIncomplete) {
        await onStartReprocessIncomplete();
      } else {
        await service.reprocessIncompleteItems();
      }
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Could not start reprocessing.",
      );
    }
  };

  const handleCancelReprocess = async () => {
    if (!activeBatch) return;
    try {
      if (onCancelBatch) {
        await onCancelBatch();
      } else {
        await service.cancelImportBatch(activeBatch.batchId);
      }
    } catch {
      // Ignore cancel race.
    }
  };

  const resetFilters = () => {
    setKindFilter("all");
    setCategoryFilter("all");
    setStatusFilter("all");
  };

  const categoryLabel = (id: CategoryId) =>
    categories.find((c) => c.id === id)?.label ?? "Uncategorized";

  const hasIncompleteVisible = items.some(
    (item) => item.status === "partial" || item.status === "failed",
  );
  const batchDone = activeBatch
    ? activeBatch.readyCount +
      activeBatch.partialCount +
      activeBatch.failedCount +
      activeBatch.cancelledCount
    : 0;
  const batchInFlight = activeBatch
    ? activeBatch.queuedCount + activeBatch.processingCount
    : 0;
  const batchPct =
    activeBatch && activeBatch.totalCount > 0
      ? Math.round((batchDone / activeBatch.totalCount) * 100)
      : 0;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3 border-b border-border pb-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">Library</h1>
          <p className="mt-0.5 text-xs text-muted tabular-nums">
            {totalCount} {totalCount === 1 ? "item" : "items"}{" "}
            {hasActiveFilters ? "matching filters" : "saved locally"}.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <div
            role="group"
            aria-label="Layout view"
            className="inline-flex gap-1 rounded-[3px] border border-border bg-surface-subtle p-0.5"
          >
            <Button
              size="icon"
              variant={layout === "list" ? "primary" : "ghost"}
              aria-label="List view"
              aria-pressed={layout === "list"}
              onClick={() => setLayout("list")}
            >
              <List className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
            <Button
              size="icon"
              variant={layout === "grid" ? "primary" : "ghost"}
              aria-label="Grid view"
              aria-pressed={layout === "grid"}
              onClick={() => setLayout("grid")}
            >
              <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
          </div>
          <Button size="sm" onClick={onOpenAdd}>
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Add</span>
          </Button>
        </div>
      </div>

      {/* One-click Offline OCR Reprocessing Banner when Tesseract is ready and partial items exist */}
      {activeBatch ? (
        <Card className="space-y-2.5 p-3.5" role="status" aria-live="polite">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="text-xs">
              <p className="font-bold text-foreground tabular-nums">
                Background OCR reprocessing: {batchDone} of{" "}
                {activeBatch.totalCount} items processed (
                {activeBatch.readyCount} ready)
              </p>
              <p className="text-[11px] text-muted">
                Processing continues automatically even if you switch to other
                pages. Manual titles, categories, and tags are preserved.
              </p>
            </div>
            <div className="flex gap-2">
              {batchInFlight > 0 && !activeBatch.cancelled ? (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={handleCancelReprocess}
                >
                  <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Cancel remaining</span>
                </Button>
              ) : onDismissBatch ? (
                <Button size="sm" variant="secondary" onClick={onDismissBatch}>
                  Dismiss
                </Button>
              ) : null}
            </div>
          </div>
          <div className="xp-progress-track w-full">
            <div
              className="xp-progress-bar transition-all duration-200"
              style={{ width: `${batchPct}%` }}
            />
          </div>
        </Card>
      ) : ocrStatus?.engineAvailable && hasIncompleteVisible ? (
        <Card className="flex flex-wrap items-center justify-between gap-3 border-border-strong bg-accent/45 p-3.5">
          <div className="text-xs">
            <p className="font-bold text-foreground">
              Local Tesseract OCR is ready (
              {ocrStatus.availableLanguages.join(", ") || "eng"})
            </p>
            <p className="mt-0.5 text-[11px] text-muted">
              Some images or files only have partial text. Reprocess them
              offline to extract text and auto-categorize them.
            </p>
          </div>
          <Button
            size="sm"
            onClick={handleReprocessIncomplete}
            disabled={isStartingReprocess}
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            <span>
              {isStartingReprocess
                ? "Queuing…"
                : "Reprocess partial / failed items"}
            </span>
          </Button>
        </Card>
      ) : null}

      {/* Filters & Sort GroupBox */}
      <Card className="grid grid-cols-1 gap-3 p-3.5 sm:grid-cols-2 lg:grid-cols-4">
        <div className="space-y-1">
          <label
            htmlFor="lib-kind-filter"
            className="block text-[11px] font-bold text-muted"
          >
            Type
          </label>
          <Select
            id="lib-kind-filter"
            value={kindFilter}
            onChange={(e) => setKindFilter(e.target.value as ItemKind | "all")}
          >
            <option value="all">All types</option>
            <option value="image">Images</option>
            <option value="pdf">PDFs</option>
            <option value="docx">Documents</option>
            <option value="text">Text / Markdown</option>
            <option value="note">Notes</option>
            <option value="url">Links</option>
          </Select>
        </div>

        <div className="space-y-1">
          <label
            htmlFor="lib-category-filter"
            className="block text-[11px] font-bold text-muted"
          >
            Category
          </label>
          <Select
            id="lib-category-filter"
            value={categoryFilter}
            onChange={(e) =>
              setCategoryFilter(e.target.value as CategoryId | "all")
            }
          >
            <option value="all">All categories</option>
            {categories.map((cat) => (
              <option key={cat.id} value={cat.id}>
                {cat.label}
              </option>
            ))}
          </Select>
        </div>

        <div className="space-y-1">
          <label
            htmlFor="lib-status-filter"
            className="block text-[11px] font-bold text-muted"
          >
            Status
          </label>
          <Select
            id="lib-status-filter"
            value={statusFilter}
            onChange={(e) =>
              setStatusFilter(e.target.value as ItemStatus | "all")
            }
          >
            <option value="all">All statuses</option>
            <option value="ready">Ready</option>
            <option value="partial">Partial text</option>
            <option value="failed">Name only</option>
            <option value="queued">Waiting</option>
            <option value="processing">Reading…</option>
          </Select>
        </div>

        <div className="space-y-1">
          <label
            htmlFor="lib-sort"
            className="block text-[11px] font-bold text-muted"
          >
            Sort by
          </label>
          <Select
            id="lib-sort"
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as LibrarySortBy)}
          >
            <option value="newest">Newest imported</option>
            <option value="oldest">Oldest imported</option>
            <option value="title">Title (A–Z)</option>
          </Select>
        </div>
      </Card>

      {hasActiveFilters ? (
        <div className="flex items-center justify-between text-xs text-muted tabular-nums">
          <span>
            Showing {items.length} of {totalCount} matching items
          </span>
          <Button variant="secondary" size="sm" onClick={resetFilters}>
            <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Reset filters</span>
          </Button>
        </div>
      ) : null}

      {/* Content States */}
      {isLoading ? (
        <Card className="p-5 text-xs text-muted" role="status">
          Loading library…
        </Card>
      ) : error ? (
        <Card
          className="flex flex-col items-start gap-2.5 border-danger/50 bg-danger-bg p-4"
          role="alert"
        >
          <div className="flex items-center gap-2 text-xs font-bold text-danger">
            <AlertCircle className="h-4 w-4" aria-hidden="true" />
            <span>Could not load library</span>
          </div>
          <p className="text-xs text-foreground">{error}</p>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              onClearSimulateError?.();
              void loadPage(0, false, false);
            }}
          >
            Try again
          </Button>
        </Card>
      ) : items.length === 0 && !hasActiveFilters ? (
        <Card className="flex flex-col items-center justify-center p-10 text-center">
          <div className="flex h-10 w-10 items-center justify-center rounded-[4px] border border-border-strong bg-accent text-accent-foreground">
            <FolderOpen className="h-5 w-5" aria-hidden="true" />
          </div>
          <h2 className="mt-3 text-sm font-bold">No items yet</h2>
          <p className="mt-1 max-w-sm text-xs text-muted">
            Add screenshots, receipts, PDFs, notes, or links. You do not need to
            rename or sort them.
          </p>
          <Button className="mt-4" onClick={onOpenAdd}>
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Add items</span>
          </Button>
        </Card>
      ) : items.length === 0 ? (
        <Card className="flex flex-col items-center justify-center p-8 text-center">
          <h2 className="text-sm font-bold">No items match your filters</h2>
          <p className="mt-1 text-xs text-muted">
            Try clearing one or more filters to see the rest of your library.
          </p>
          <Button variant="secondary" className="mt-3.5" onClick={resetFilters}>
            Reset filters
          </Button>
        </Card>
      ) : (
        <>
          {layout === "list" ? (
            <Card className="overflow-hidden">
              <div className="flex items-center justify-between border-b border-border bg-surface-subtle px-3.5 py-1.5 text-[11px] font-bold text-muted">
                <span>Item</span>
                <span>Category &amp; Status</span>
              </div>
              <div className="divide-y divide-border/70">
                {items.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => onSelectItem(item.id)}
                    className="flex w-full cursor-pointer flex-wrap items-center justify-between gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-accent/55"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[3px] border border-border-strong bg-accent text-accent-foreground">
                        <ItemKindIcon kind={item.kind} className="h-4 w-4" />
                      </span>
                      <div className="min-w-0">
                        <p className="truncate text-xs font-semibold text-foreground">
                          {item.displayTitle}
                        </p>
                        <p className="truncate text-[11px] text-muted tabular-nums">
                          {itemKindLabel(item.kind)} · {item.originalName} ·{" "}
                          {formatShortDate(item.importedAt)}
                        </p>
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      <Badge tone="neutral">
                        {categoryLabel(item.categoryId)}
                      </Badge>
                      <StatusBadge status={item.status} />
                    </div>
                  </button>
                ))}
              </div>
            </Card>
          ) : (
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {items.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onSelectItem(item.id)}
                  className="xp-panel flex cursor-pointer flex-col justify-between p-3.5 text-left transition-colors hover:border-border-strong hover:bg-accent/35"
                >
                  <div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex h-8 w-8 items-center justify-center rounded-[3px] border border-border-strong bg-accent text-accent-foreground">
                        <ItemKindIcon kind={item.kind} />
                      </span>
                      <StatusBadge status={item.status} />
                    </div>
                    <p className="mt-2.5 line-clamp-2 text-xs font-bold text-foreground">
                      {item.displayTitle}
                    </p>
                    <p className="mt-1 truncate text-[11px] text-muted">
                      {item.originalName}
                    </p>
                  </div>
                  <div className="mt-3 flex items-center justify-between gap-2 border-t border-border pt-2.5 text-[11px] text-muted tabular-nums">
                    <Badge tone="neutral">
                      {categoryLabel(item.categoryId)}
                    </Badge>
                    <span>{formatShortDate(item.importedAt)}</span>
                  </div>
                </button>
              ))}
            </div>
          )}

          {hasMore ? (
            <div className="flex justify-center pt-1">
              <Button
                variant="secondary"
                onClick={() => void loadPage(items.length, true)}
                disabled={isLoadingMore}
              >
                {isLoadingMore
                  ? "Loading more…"
                  : `Load more (${items.length} of ${totalCount})`}
              </Button>
            </div>
          ) : null}
        </>
      )}
    </div>
  );
}
