import { useState, type FormEvent } from "react";
import { ArrowRight, Folder, FolderOpen, Plus, Search } from "lucide-react";
import { ItemKindIcon, StatusBadge } from "@/components/ItemMeta";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Input } from "@/components/ui/Input";
import { formatShortDate } from "@/lib/formatters";
import type {
  CategoryDefinition,
  CategoryId,
  LibraryItem,
} from "@/lib/types/domain";

export interface HomeScreenProps {
  items: LibraryItem[];
  totalCount: number;
  categoryCounts: Record<string, number>;
  categories: CategoryDefinition[];
  isLoading: boolean;
  onQuickSearch: (query: string) => void;
  onOpenAdd: () => void;
  onSelectCategory: (categoryId: CategoryId) => void;
  onSelectItem: (itemId: string) => void;
  onOpenLibrary: () => void;
}

export function HomeScreen({
  items,
  totalCount,
  categoryCounts,
  categories,
  isLoading,
  onQuickSearch,
  onOpenAdd,
  onSelectCategory,
  onSelectItem,
  onOpenLibrary,
}: HomeScreenProps) {
  const [query, setQuery] = useState("");

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    onQuickSearch(query);
  };

  const recentItems = items.slice(0, 6);

  return (
    <div className="space-y-6">
      <section className="flex flex-wrap items-end justify-between gap-3 border-b border-border pb-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">Home</h1>
          <p className="mt-0.5 text-xs text-muted">
            Search anything you saved or capture new files, notes, and links.
          </p>
        </div>
        <Button onClick={onOpenAdd}>
          <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Add items</span>
        </Button>
      </section>

      {/* XP Search Box */}
      <Card className="p-3.5">
        <form
          onSubmit={handleSubmit}
          className="flex flex-col gap-2 sm:flex-row"
        >
          <div className="relative flex-1">
            <label htmlFor="home-search-input" className="sr-only">
              Search your saved items
            </label>
            <Search
              className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-muted"
              aria-hidden="true"
            />
            <Input
              id="home-search-input"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder='Try "laptop warranty", "networking subnet", or "resibo"…'
              className="h-8 pl-8 text-xs"
            />
          </div>
          <Button type="submit">Search</Button>
        </form>
      </Card>

      {/* Category Folder Tiles */}
      <section aria-labelledby="home-shortcuts-heading" className="space-y-2.5">
        <h2
          id="home-shortcuts-heading"
          className="text-xs font-bold tracking-wide text-muted uppercase"
        >
          Categories
        </h2>
        <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
          {categories
            .filter((c) => c.id !== "uncategorized")
            .map((category) => {
              const count = categoryCounts[category.id] ?? 0;
              return (
                <button
                  key={category.id}
                  type="button"
                  onClick={() => onSelectCategory(category.id)}
                  className="xp-btn flex cursor-pointer items-center justify-between gap-2 px-3 py-2.5 text-left"
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <Folder
                      className="h-4 w-4 shrink-0 text-primary"
                      aria-hidden="true"
                    />
                    <span className="truncate text-xs font-semibold text-foreground">
                      {category.label}
                    </span>
                  </span>
                  <span className="rounded-[2px] border border-border bg-surface px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-muted">
                    {count}
                  </span>
                </button>
              );
            })}
        </div>
      </section>

      {/* Recent Items Explorer List */}
      <section aria-labelledby="home-recent-heading" className="space-y-2.5">
        <div className="flex items-center justify-between">
          <h2
            id="home-recent-heading"
            className="text-xs font-bold tracking-wide text-muted uppercase"
          >
            Recent items
          </h2>
          {totalCount > 0 ? (
            <Button variant="secondary" size="sm" onClick={onOpenLibrary}>
              <span className="tabular-nums">View all ({totalCount})</span>
              <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
          ) : null}
        </div>

        {isLoading ? (
          <Card className="p-5 text-xs text-muted" role="status">
            Loading recent items…
          </Card>
        ) : recentItems.length === 0 ? (
          <Card className="flex flex-col items-center justify-center p-10 text-center">
            <div className="flex h-10 w-10 items-center justify-center rounded-[4px] border border-border-strong bg-accent text-accent-foreground">
              <FolderOpen className="h-5 w-5" aria-hidden="true" />
            </div>
            <h3 className="mt-3 text-sm font-bold">Your library is empty</h3>
            <p className="mt-1 max-w-sm text-xs text-muted">
              Add a screenshot, receipt, PDF, note, or link to get started. No
              folders or labels required.
            </p>
            <Button className="mt-4" onClick={onOpenAdd}>
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Add your first item</span>
            </Button>
          </Card>
        ) : (
          <Card className="overflow-hidden">
            <div className="flex items-center justify-between border-b border-border bg-surface-subtle px-3.5 py-1.5 text-[11px] font-bold text-muted">
              <span>Name</span>
              <span>Status</span>
            </div>
            <div className="divide-y divide-border/70">
              {recentItems.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onSelectItem(item.id)}
                  className="flex w-full cursor-pointer items-center justify-between gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-accent/55"
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[3px] border border-border-strong bg-accent text-accent-foreground">
                      <ItemKindIcon kind={item.kind} className="h-3.5 w-3.5" />
                    </span>
                    <div className="min-w-0">
                      <p className="truncate text-xs font-semibold text-foreground">
                        {item.displayTitle}
                      </p>
                      <p className="truncate text-[11px] tabular-nums text-muted">
                        {item.originalName} · {formatShortDate(item.importedAt)}
                      </p>
                    </div>
                  </div>
                  <div className="shrink-0">
                    <StatusBadge status={item.status} />
                  </div>
                </button>
              ))}
            </div>
          </Card>
        )}
      </section>
    </div>
  );
}
