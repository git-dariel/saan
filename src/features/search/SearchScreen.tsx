import { useEffect, useRef, useState } from "react";
import { AlertCircle, Info, RotateCcw, Search } from "lucide-react";
import { ItemKindIcon, StatusBadge } from "@/components/ItemMeta";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Input } from "@/components/ui/Input";
import { Select } from "@/components/ui/Select";
import { formatShortDate } from "@/lib/formatters";
import type { OrganizerService } from "@/lib/services/organizerService";
import type {
  CategoryDefinition,
  CategoryId,
  ItemKind,
  MatchReason,
  SearchFilters,
  SearchResult,
} from "@/lib/types/domain";

const PAGE_SIZE = 25;

export interface SearchScreenProps {
  service: OrganizerService;
  categories: CategoryDefinition[];
  initialQuery?: string;
  focusSignal: number;
  onSelectItem: (itemId: string, matchReasons: MatchReason[]) => void;
}

export function SearchScreen({
  service,
  categories,
  initialQuery = "",
  focusSignal,
  onSelectItem,
}: SearchScreenProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const requestSeqRef = useRef(0);

  const [queryText, setQueryText] = useState(initialQuery);
  const [filters, setFilters] = useState<SearchFilters>({
    kind: "all",
    categoryId: "all",
    dateRange: "all",
  });
  const [results, setResults] = useState<SearchResult[]>([]);
  const [totalCount, setTotalCount] = useState(0);
  const [hasMore, setHasMore] = useState(false);
  const [guidance, setGuidance] = useState<string | null>(null);
  const [isSearching, setIsSearching] = useState(false);
  const [isLoadingMore, setIsLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setQueryText(initialQuery);
  }, [initialQuery]);

  useEffect(() => {
    inputRef.current?.focus();
  }, [focusSignal]);

  useEffect(() => {
    const seq = ++requestSeqRef.current;
    setIsSearching(true);
    setError(null);

    const timer = window.setTimeout(async () => {
      try {
        const resp = await service.searchItems({
          text: queryText,
          filters,
          limit: PAGE_SIZE,
          offset: 0,
        });
        // Discard stale responses from superseded searches.
        if (requestSeqRef.current !== seq) return;
        setResults(resp.results);
        setTotalCount(resp.totalCount);
        setHasMore(resp.hasMore);
        setGuidance(resp.guidance ?? null);
        setIsSearching(false);
      } catch (err) {
        if (requestSeqRef.current !== seq) return;
        setError(err instanceof Error ? err.message : "Search failed.");
        setIsSearching(false);
      }
    }, 180);

    return () => {
      window.clearTimeout(timer);
    };
  }, [service, queryText, filters]);

  const handleLoadMore = async () => {
    const seq = requestSeqRef.current;
    setIsLoadingMore(true);
    try {
      const resp = await service.searchItems({
        text: queryText,
        filters,
        limit: PAGE_SIZE,
        offset: results.length,
      });
      if (requestSeqRef.current !== seq) return;
      setResults((prev) => [...prev, ...resp.results]);
      setTotalCount(resp.totalCount);
      setHasMore(resp.hasMore);
    } catch (err) {
      if (requestSeqRef.current !== seq) return;
      setError(err instanceof Error ? err.message : "Could not load more.");
    } finally {
      if (requestSeqRef.current === seq) {
        setIsLoadingMore(false);
      }
    }
  };

  const hasFilters =
    filters.kind !== "all" ||
    filters.categoryId !== "all" ||
    filters.dateRange !== "all";

  const clearAll = () => {
    setQueryText("");
    setFilters({ kind: "all", categoryId: "all", dateRange: "all" });
    inputRef.current?.focus();
  };

  return (
    <div className="space-y-5">
      <div className="border-b border-border pb-3">
        <h1 className="text-xl font-bold tracking-tight">Search</h1>
        <p className="mt-0.5 text-xs text-muted">
          Deterministic offline search across titles, filenames, notes, and
          extracted text (supports quoted phrases, typos, and curated
          English/Filipino synonyms). Press Ctrl+K anytime.
        </p>
      </div>

      <Card className="space-y-3.5 p-4">
        <div className="relative">
          <label htmlFor="global-search-field" className="sr-only">
            Search saved items
          </label>
          <Search
            className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted"
            aria-hidden="true"
          />
          <Input
            ref={inputRef}
            id="global-search-field"
            type="search"
            value={queryText}
            onChange={(e) => setQueryText(e.target.value)}
            placeholder='Search keywords, "exact phrases", or "apartment below 15000"…'
            className="h-9 pl-8 text-xs"
          />
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="space-y-1">
            <label
              htmlFor="search-kind"
              className="block text-[11px] font-bold text-muted"
            >
              Type
            </label>
            <Select
              id="search-kind"
              value={filters.kind ?? "all"}
              onChange={(e) =>
                setFilters((prev) => ({
                  ...prev,
                  kind: e.target.value as ItemKind | "all",
                }))
              }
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
              htmlFor="search-category"
              className="block text-[11px] font-bold text-muted"
            >
              Category
            </label>
            <Select
              id="search-category"
              value={filters.categoryId ?? "all"}
              onChange={(e) =>
                setFilters((prev) => ({
                  ...prev,
                  categoryId: e.target.value as CategoryId | "all",
                }))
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
              htmlFor="search-date"
              className="block text-[11px] font-bold text-muted"
            >
              Imported date
            </label>
            <Select
              id="search-date"
              value={filters.dateRange ?? "all"}
              onChange={(e) =>
                setFilters((prev) => ({
                  ...prev,
                  dateRange: e.target.value as SearchFilters["dateRange"],
                }))
              }
            >
              <option value="all">Any time</option>
              <option value="7d">Last 7 days</option>
              <option value="30d">Last 30 days</option>
              <option value="1y">Last year</option>
            </Select>
          </div>
        </div>

        {hasFilters || queryText.trim() ? (
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-2.5 text-xs text-muted tabular-nums">
            <span aria-live="polite">
              {isSearching
                ? "Searching…"
                : `${totalCount} ${totalCount === 1 ? "result" : "results"}`}
            </span>
            <Button variant="secondary" size="sm" onClick={clearAll}>
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Clear search &amp; filters</span>
            </Button>
          </div>
        ) : null}
      </Card>

      {guidance && results.length > 0 ? (
        <div
          role="status"
          className="flex items-start gap-2 rounded-[3px] border border-border-strong bg-accent/60 px-3 py-2 text-xs text-accent-foreground"
        >
          <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <span>{guidance}</span>
        </div>
      ) : null}

      {error ? (
        <Card
          className="flex items-center gap-2 border-danger/50 bg-danger-bg p-3.5 text-xs text-danger"
          role="alert"
        >
          <AlertCircle className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>{error}</span>
        </Card>
      ) : results.length === 0 && !isSearching ? (
        <Card className="space-y-3 p-8 text-center">
          <h2 className="text-sm font-bold">No matching items found</h2>
          <p className="mx-auto max-w-md text-xs text-muted">
            {guidance ??
              "Offline keyword search matches exact words, filenames, and curated English/Filipino synonyms. Try shorter keywords, check spelling, or clear active filters."}
          </p>
          <div className="flex justify-center gap-2">
            <Button variant="secondary" onClick={clearAll}>
              Clear filters
            </Button>
          </div>
        </Card>
      ) : (
        <div className="space-y-2.5">
          {!queryText.trim() ? (
            <p className="text-xs font-bold tracking-wide text-muted uppercase">
              Recent items
            </p>
          ) : null}
          {results.map(({ item, snippet, matchReasons }) => (
            <Card
              key={item.id}
              className="overflow-hidden transition-colors hover:border-border-strong"
            >
              <button
                type="button"
                onClick={() => onSelectItem(item.id, matchReasons)}
                className="flex w-full cursor-pointer flex-col gap-2 p-3.5 text-left transition-colors hover:bg-accent/45"
              >
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[3px] border border-border-strong bg-accent text-accent-foreground">
                      <ItemKindIcon kind={item.kind} />
                    </span>
                    <div className="min-w-0">
                      <p className="truncate text-xs font-bold text-foreground">
                        {item.displayTitle}
                      </p>
                      <p className="truncate text-[11px] text-muted tabular-nums">
                        {item.originalName} · {formatShortDate(item.importedAt)}
                      </p>
                    </div>
                  </div>
                  <StatusBadge status={item.status} />
                </div>

                <p className="text-xs leading-relaxed text-muted">{snippet}</p>

                {matchReasons.length > 0 ? (
                  <div className="flex flex-wrap gap-1.5">
                    {matchReasons.map((reason) => (
                      <Badge key={reason} tone="accent">
                        {reason}
                      </Badge>
                    ))}
                  </div>
                ) : null}
              </button>
            </Card>
          ))}

          {hasMore ? (
            <div className="flex justify-center pt-1">
              <Button
                variant="secondary"
                onClick={handleLoadMore}
                disabled={isLoadingMore}
              >
                {isLoadingMore
                  ? "Loading more…"
                  : `Load more (${results.length} of ${totalCount})`}
              </Button>
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}
