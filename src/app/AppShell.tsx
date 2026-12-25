import type { ReactNode } from "react";
import {
  FolderOpen,
  Home,
  Info,
  Plus,
  Search,
  Settings,
  XCircle,
} from "lucide-react";
import { SaanMark, SaanWordmark } from "@/components/SaanLogo";
import { Button } from "@/components/ui/Button";
import type { BatchProgressSnapshot } from "@/lib/types/domain";
import { cn } from "@/lib/utils";

export type NavRoute = "home" | "library" | "search" | "settings";

export interface AppShellProps {
  activeRoute: NavRoute;
  onNavigate: (route: NavRoute) => void;
  onOpenAdd: () => void;
  itemCount: number;
  isMockMode: boolean;
  activeBatch?: BatchProgressSnapshot | null;
  onCancelBatch?: () => void;
  children: ReactNode;
}

const NAV_ITEMS: Array<{
  id: NavRoute;
  label: string;
  icon: typeof Home;
}> = [
  { id: "home", label: "Home", icon: Home },
  { id: "library", label: "Library", icon: FolderOpen },
  { id: "search", label: "Search", icon: Search },
  { id: "settings", label: "Settings", icon: Settings },
];

export function AppShell({
  activeRoute,
  onNavigate,
  onOpenAdd,
  itemCount,
  isMockMode,
  activeBatch = null,
  onCancelBatch,
  children,
}: AppShellProps) {
  const batchInFlight = activeBatch
    ? activeBatch.queuedCount + activeBatch.processingCount
    : 0;
  const batchDone = activeBatch
    ? activeBatch.readyCount +
      activeBatch.partialCount +
      activeBatch.failedCount +
      activeBatch.cancelledCount
    : 0;
  const batchPct =
    activeBatch && activeBatch.totalCount > 0
      ? Math.round((batchDone / activeBatch.totalCount) * 100)
      : 0;
  return (
    <div className="flex h-screen flex-col overflow-hidden bg-background text-foreground md:flex-row">
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:rounded-[3px] focus:bg-primary focus:px-3 focus:py-2 focus:text-xs focus:font-semibold focus:text-primary-foreground"
      >
        Skip to main content
      </a>

      {/* Fixed Windows XP Explorer Task Pane Sidebar */}
      <aside
        aria-label="Primary navigation"
        className="xp-task-pane hidden h-full w-60 shrink-0 flex-col gap-3 overflow-y-auto p-3 md:flex"
      >
        <div className="flex items-center gap-2.5 px-1 py-1 text-white">
          <SaanMark variant="inverse" className="h-8 w-8" />
          <div className="min-w-0">
            <p className="truncate leading-none">
              <SaanWordmark className="text-base text-white drop-shadow-[1px_1px_0_rgba(0,0,0,0.4)]" />
            </p>
            <p className="mt-1 truncate text-[11px] text-white/85">
              Find what you&apos;ve saved.
            </p>
          </div>
        </div>

        {/* XP Task Group: Capture */}
        <div className="xp-task-group">
          <div className="xp-task-group-header-primary flex items-center justify-between px-3 py-1.5">
            <span>File &amp; Capture Tasks</span>
          </div>
          <div className="xp-task-group-body p-2.5">
            <Button
              className="w-full justify-center"
              onClick={onOpenAdd}
              aria-label="Add item"
            >
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Add</span>
            </Button>
          </div>
        </div>

        {/* XP Task Group: Navigation */}
        <div className="xp-task-group">
          <div className="xp-task-group-header flex items-center justify-between px-3 py-1.5">
            <span>Explorer</span>
          </div>
          <nav
            className="xp-task-group-body flex flex-col gap-1 p-2"
            aria-label="Sections"
          >
            {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
              const active = activeRoute === id;
              return (
                <button
                  key={id}
                  type="button"
                  aria-current={active ? "page" : undefined}
                  onClick={() => onNavigate(id)}
                  className={cn(
                    "flex w-full cursor-pointer items-center justify-between rounded-[3px] px-2.5 py-1.5 text-xs transition-colors",
                    active
                      ? "xp-btn-primary font-semibold"
                      : "text-accent-foreground hover:bg-surface/65 hover:underline",
                  )}
                >
                  <span className="flex items-center gap-2">
                    <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>{label}</span>
                  </span>
                  {id === "library" ? (
                    <span
                      className={cn(
                        "rounded-[2px] border px-1.5 py-0.5 text-[10px] font-semibold tabular-nums",
                        active
                          ? "border-white/40 bg-white/20 text-white"
                          : "border-border-strong bg-surface text-foreground",
                      )}
                    >
                      {itemCount}
                    </span>
                  ) : null}
                </button>
              );
            })}
          </nav>
        </div>
      </aside>

      {/* Main Column (No Desktop Top Bar; Independently Scrollable) */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {/* Narrow-width navigation only (< md) */}
        <header className="xp-titlebar flex shrink-0 items-center justify-between gap-2 px-3 py-2 md:hidden">
          <nav
            aria-label="Mobile navigation"
            className="flex gap-1 overflow-x-auto"
          >
            {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
              const active = activeRoute === id;
              return (
                <button
                  key={id}
                  type="button"
                  aria-current={active ? "page" : undefined}
                  onClick={() => onNavigate(id)}
                  className={cn(
                    "inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-[3px] px-2.5 py-1 text-xs font-medium transition-colors",
                    active
                      ? "bg-surface text-foreground shadow-xs"
                      : "text-white hover:bg-white/15",
                  )}
                >
                  <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{label}</span>
                </button>
              );
            })}
          </nav>
          <Button size="sm" variant="secondary" onClick={onOpenAdd}>
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Add</span>
          </Button>
        </header>

        {isMockMode ? (
          <div
            role="status"
            aria-live="polite"
            className="shrink-0 border-b border-border bg-surface-subtle px-4 py-1.5 text-xs text-muted"
          >
            <div className="mx-auto flex max-w-5xl items-center gap-2">
              <Info className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span>
                <strong className="text-foreground">Test Preview Mode:</strong>{" "}
                Using isolated synthetic in-memory fixtures.
              </span>
            </div>
          </div>
        ) : null}

        <main
          id="main-content"
          tabIndex={-1}
          className="min-h-0 flex-1 overflow-y-auto"
        >
          <div className="mx-auto w-full max-w-5xl p-4 sm:p-6">{children}</div>
        </main>

        {/* Persistent Windows XP Status Bar while background OCR/import runs */}
        {activeBatch && batchInFlight > 0 ? (
          <footer
            role="status"
            aria-live="polite"
            aria-label="Background processing status"
            className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-t border-border bg-surface-subtle px-4 py-1.5 text-xs"
          >
            <div className="flex min-w-0 flex-1 items-center gap-3">
              <span className="shrink-0 font-semibold text-foreground tabular-nums">
                Background OCR / indexing: {batchDone} of{" "}
                {activeBatch.totalCount} ({activeBatch.readyCount} ready)
              </span>
              <div className="xp-progress-track hidden max-w-xs flex-1 sm:block">
                <div
                  className="xp-progress-bar transition-all duration-200"
                  style={{ width: `${batchPct}%` }}
                />
              </div>
            </div>
            {!activeBatch.cancelled && onCancelBatch ? (
              <Button size="sm" variant="secondary" onClick={onCancelBatch}>
                <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Cancel</span>
              </Button>
            ) : null}
          </footer>
        ) : null}
      </div>
    </div>
  );
}
