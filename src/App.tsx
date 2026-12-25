import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AppShell, type NavRoute } from "@/app/AppShell";
import { SaanMark, SaanWordmark } from "@/components/SaanLogo";
import { AddScreen } from "@/features/capture/AddScreen";
import { HomeScreen } from "@/features/home/HomeScreen";
import { WelcomeScreen } from "@/features/home/WelcomeScreen";
import { DetailsScreen } from "@/features/library/DetailsScreen";
import { LibraryScreen } from "@/features/library/LibraryScreen";
import { SearchScreen } from "@/features/search/SearchScreen";
import { SettingsScreen } from "@/features/settings/SettingsScreen";
import { useTheme } from "@/lib/hooks/useTheme";
import type {
  CreateNoteOrUrlInput,
  OrganizerService,
} from "@/lib/services/organizerService";
import {
  isTauriRuntime,
  TauriOrganizerService,
} from "@/lib/services/tauriOrganizerService";
import type {
  AppSettings,
  BatchProgressSnapshot,
  CategoryId,
  LibraryCounts,
  LibraryItem,
  MatchReason,
} from "@/lib/types/domain";

export interface AppProps {
  service?: OrganizerService;
}

type ActiveView =
  | { type: "route"; route: NavRoute }
  | { type: "add" }
  | {
      type: "details";
      itemId: string;
      returnRoute: NavRoute;
      matchReasons?: MatchReason[];
    };

export function App({ service: providedService }: AppProps) {
  const desktopAvailable = Boolean(providedService) || isTauriRuntime();
  const service = useMemo<OrganizerService | null>(() => {
    if (providedService) return providedService;
    if (isTauriRuntime()) return new TauriOrganizerService();
    return null;
  }, [providedService]);

  const categories = useMemo(
    () => (service ? service.getCategories() : []),
    [service],
  );

  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [recentItems, setRecentItems] = useState<LibraryItem[]>([]);
  const [libraryCounts, setLibraryCounts] = useState<LibraryCounts>({
    totalCount: 0,
    categoryCounts: {},
  });
  const [selectedDetailItem, setSelectedDetailItem] =
    useState<LibraryItem | null>(null);
  const [isLoadingItems, setIsLoadingItems] = useState(true);
  const [refreshSignal, setRefreshSignal] = useState(0);
  const [simulateLibraryError, setSimulateLibraryError] = useState(false);
  const [activeBackgroundBatch, setActiveBackgroundBatch] =
    useState<BatchProgressSnapshot | null>(null);
  const [isStartingReprocess, setIsStartingReprocess] = useState(false);
  const lastBatchRefreshAtRef = useRef(0);

  const [view, setView] = useState<ActiveView>({
    type: "route",
    route: "home",
  });
  const [libraryInitialCategory, setLibraryInitialCategory] = useState<
    CategoryId | "all"
  >("all");
  const [searchInitialQuery, setSearchInitialQuery] = useState("");
  const [searchFocusSignal, setSearchFocusSignal] = useState(0);

  useTheme(settings?.theme ?? "system");

  const loadRecent = useCallback(async () => {
    if (!service) return;
    setIsLoadingItems(true);
    try {
      const [list, counts] = await Promise.all([
        service.listItems(),
        service.getLibraryCounts(),
      ]);
      setRecentItems(list);
      setLibraryCounts(counts);
    } finally {
      setIsLoadingItems(false);
    }
  }, [service]);

  useEffect(() => {
    if (!service) return;
    let active = true;
    (async () => {
      const loadedSettings = await service.getSettings();
      if (!active) return;
      setSettings(loadedSettings);
      await loadRecent();
    })();
    return () => {
      active = false;
    };
  }, [service, loadRecent]);

  const openSearch = useCallback((initial = "") => {
    setSearchInitialQuery(initial);
    setView({ type: "route", route: "search" });
    setSearchFocusSignal((n) => n + 1);
  }, []);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (settings?.onboardingCompleted) {
          openSearch("");
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [settings?.onboardingCompleted, openSearch]);

  const refreshAll = useCallback(async () => {
    if (!service) return;
    await loadRecent();
    setSettings(await service.getSettings());
    setRefreshSignal((n) => n + 1);
  }, [loadRecent, service]);

  // Keep background import / OCR progress alive across every page navigation.
  useEffect(() => {
    if (!service) return;
    let active = true;
    let unsubscribe: (() => void) | null = null;

    (async () => {
      try {
        const recent = await service.listRecentImportBatches();
        const latest = recent[0];
        if (
          active &&
          latest &&
          latest.queuedCount + latest.processingCount > 0
        ) {
          setActiveBackgroundBatch(latest);
        }
      } catch {
        // Non-fatal initial check.
      }

      unsubscribe = await service.subscribeBatchProgress((snapshot) => {
        if (!active) return;
        setActiveBackgroundBatch(snapshot);
        const inFlight = snapshot.queuedCount + snapshot.processingCount;
        const now = Date.now();
        if (inFlight === 0 || now - lastBatchRefreshAtRef.current >= 1500) {
          lastBatchRefreshAtRef.current = now;
          void refreshAll();
        }
      });
    })();

    return () => {
      active = false;
      if (unsubscribe) unsubscribe();
    };
  }, [service, refreshAll]);

  const handleStartReprocessIncomplete = useCallback(async () => {
    if (!service) return null;
    setIsStartingReprocess(true);
    try {
      const batch = await service.reprocessIncompleteItems();
      if (batch) {
        setActiveBackgroundBatch(batch);
      }
      await refreshAll();
      return batch;
    } finally {
      setIsStartingReprocess(false);
    }
  }, [service, refreshAll]);

  const handleCancelBackgroundBatch = useCallback(async () => {
    if (!service || !activeBackgroundBatch) return;
    const updated = await service.cancelImportBatch(
      activeBackgroundBatch.batchId,
    );
    setActiveBackgroundBatch(updated);
    await refreshAll();
  }, [service, activeBackgroundBatch, refreshAll]);

  const handleSaveNoteOrUrl = useCallback(
    async (input: CreateNoteOrUrlInput) => {
      if (!service) return;
      await service.createNoteOrUrl(input);
      await refreshAll();
    },
    [service, refreshAll],
  );

  const openItemDetails = useCallback(
    async (
      itemId: string,
      returnRoute: NavRoute,
      matchReasons: MatchReason[] = [],
    ) => {
      if (!service) return;
      const found =
        recentItems.find((i) => i.id === itemId) ??
        (await service.getItem(itemId));
      if (!found) return;
      setSelectedDetailItem(found);
      setView({ type: "details", itemId, returnRoute, matchReasons });
    },
    [service, recentItems],
  );

  if (!desktopAvailable || !service) {
    return (
      <main className="flex min-h-screen items-center justify-center bg-background p-6 text-foreground">
        <div className="xp-panel max-w-md p-6 text-center">
          <div className="flex flex-col items-center gap-2">
            <SaanMark className="h-10 w-10" />
            <h1 className="text-xl font-bold">
              <SaanWordmark />
            </h1>
            <p className="text-xs font-medium text-muted">
              Find what you&apos;ve saved.
            </p>
          </div>
          <p className="mt-3 text-sm text-muted">
            This local-first desktop app requires the Tauri desktop runtime to
            access your private local library. Launch the desktop app via{" "}
            <code>pnpm tauri:dev</code> or the installed Windows binary.
          </p>
        </div>
      </main>
    );
  }

  if (!settings) {
    return (
      <main
        className="flex min-h-screen items-center justify-center bg-background p-6 text-sm text-muted"
        role="status"
      >
        Loading Saan…
      </main>
    );
  }

  if (!settings.onboardingCompleted) {
    return (
      <WelcomeScreen
        service={service}
        storagePathDisplay={settings.storagePathDisplay}
        onGetStarted={async (mode) => {
          if (service.isMockService) {
            await service.resetDemoLibrary(mode);
          }
          const updated = await service.updateSettings({
            onboardingCompleted: true,
          });
          setSettings(updated);
          await refreshAll();
          setView({ type: "route", route: "home" });
        }}
        onStartAndAdd={async () => {
          const updated = await service.updateSettings({
            onboardingCompleted: true,
          });
          setSettings(updated);
          await refreshAll();
          setView({ type: "add" });
        }}
      />
    );
  }

  const activeNavRoute: NavRoute =
    view.type === "route"
      ? view.route
      : view.type === "details"
        ? view.returnRoute
        : "library";

  const activeDetailItem =
    view.type === "details"
      ? (recentItems.find((item) => item.id === view.itemId) ??
        selectedDetailItem)
      : null;

  return (
    <AppShell
      activeRoute={activeNavRoute}
      onNavigate={(route) => {
        if (route === "library") {
          setLibraryInitialCategory("all");
        }
        setView({ type: "route", route });
      }}
      onOpenAdd={() => setView({ type: "add" })}
      itemCount={libraryCounts.totalCount}
      isMockMode={service.isMockService}
      activeBatch={activeBackgroundBatch}
      onCancelBatch={() => void handleCancelBackgroundBatch()}
    >
      {view.type === "add" ? (
        <AddScreen
          service={service}
          onSaveNoteOrUrl={handleSaveNoteOrUrl}
          onLibraryChanged={refreshAll}
          onDone={() => setView({ type: "route", route: "library" })}
        />
      ) : view.type === "details" && activeDetailItem ? (
        <DetailsScreen
          key={activeDetailItem.id}
          service={service}
          item={activeDetailItem}
          categories={categories}
          matchReasons={view.matchReasons}
          onBack={() => setView({ type: "route", route: view.returnRoute })}
          onItemMutated={async (updated) => {
            setSelectedDetailItem(updated);
            await refreshAll();
          }}
          onRemoveItem={async (id) => {
            await service.removeItem(id);
            setSelectedDetailItem(null);
            await refreshAll();
            setView({ type: "route", route: "library" });
          }}
        />
      ) : activeNavRoute === "home" ? (
        <HomeScreen
          items={recentItems}
          totalCount={libraryCounts.totalCount}
          categoryCounts={libraryCounts.categoryCounts}
          categories={categories}
          isLoading={isLoadingItems}
          onQuickSearch={(q) => openSearch(q)}
          onOpenAdd={() => setView({ type: "add" })}
          onSelectCategory={(cat) => {
            setLibraryInitialCategory(cat);
            setView({ type: "route", route: "library" });
          }}
          onSelectItem={(itemId) => void openItemDetails(itemId, "home")}
          onOpenLibrary={() => {
            setLibraryInitialCategory("all");
            setView({ type: "route", route: "library" });
          }}
        />
      ) : activeNavRoute === "library" ? (
        <LibraryScreen
          key={libraryInitialCategory}
          service={service}
          categories={categories}
          initialCategory={libraryInitialCategory}
          refreshSignal={refreshSignal}
          simulateError={simulateLibraryError}
          onClearSimulateError={() => setSimulateLibraryError(false)}
          onOpenAdd={() => setView({ type: "add" })}
          activeBatch={activeBackgroundBatch}
          isStartingReprocess={isStartingReprocess}
          onStartReprocessIncomplete={handleStartReprocessIncomplete}
          onCancelBatch={handleCancelBackgroundBatch}
          onDismissBatch={() => setActiveBackgroundBatch(null)}
          onSelectItem={(itemId) => void openItemDetails(itemId, "library")}
        />
      ) : activeNavRoute === "search" ? (
        <SearchScreen
          service={service}
          categories={categories}
          initialQuery={searchInitialQuery}
          focusSignal={searchFocusSignal}
          onSelectItem={(itemId, reasons) =>
            void openItemDetails(itemId, "search", reasons)
          }
        />
      ) : (
        <SettingsScreen
          service={service}
          settings={settings}
          onStartReprocessIncomplete={handleStartReprocessIncomplete}
          onUpdateSettings={async (patch) => {
            setSettings(await service.updateSettings(patch));
          }}
          onResetDemo={async (mode) => {
            await service.resetDemoLibrary(mode);
            await refreshAll();
          }}
          onReopenWelcome={async () => {
            setSettings(
              await service.updateSettings({ onboardingCompleted: false }),
            );
          }}
          onSimulateLibraryError={() => {
            setSimulateLibraryError(true);
            setView({ type: "route", route: "library" });
          }}
        />
      )}
    </AppShell>
  );
}

export default App;
