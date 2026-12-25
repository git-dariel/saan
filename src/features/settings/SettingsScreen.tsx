import { useEffect, useState } from "react";
import {
  AlertTriangle,
  ArchiveRestore,
  ChevronDown,
  ChevronUp,
  Download,
  HardDrive,
  Monitor,
  Moon,
  RefreshCw,
  RotateCcw,
  Shield,
  Sun,
} from "lucide-react";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Dialog } from "@/components/ui/Dialog";
import { Select } from "@/components/ui/Select";
import { formatBytes } from "@/lib/formatters";
import type { OrganizerService } from "@/lib/services/organizerService";
import type {
  AppSettings,
  BatchProgressSnapshot,
  ConcurrencyProfile,
  OcrAvailability,
  OcrLanguagePreference,
  ThemePreference,
} from "@/lib/types/domain";
import { cn } from "@/lib/utils";

export interface SettingsScreenProps {
  service: OrganizerService;
  settings: AppSettings;
  onStartReprocessIncomplete?: () => Promise<BatchProgressSnapshot | null>;
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onResetDemo: (mode: "populated" | "empty") => Promise<void>;
  onReopenWelcome: () => Promise<void>;
  onSimulateLibraryError: () => void;
}

const THEME_OPTIONS: Array<{
  mode: ThemePreference;
  label: string;
  subtitle: string;
  Icon: typeof Monitor;
}> = [
  { mode: "system", label: "System", subtitle: "Match Windows", Icon: Monitor },
  { mode: "light", label: "Light", subtitle: "XP Luna Blue", Icon: Sun },
  { mode: "dark", label: "Dark", subtitle: "XP Royale Noir", Icon: Moon },
];

export function SettingsScreen({
  service,
  settings,
  onStartReprocessIncomplete,
  onUpdateSettings,
  onResetDemo,
  onReopenWelcome,
  onSimulateLibraryError,
}: SettingsScreenProps) {
  const [confirmExport, setConfirmExport] = useState(false);
  const [confirmRestore, setConfirmRestore] = useState(false);
  const [isBackupBusy, setIsBackupBusy] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [showDiagnostics, setShowDiagnostics] = useState(
    settings.showDiagnosticsByDefault,
  );
  const [ocrStatus, setOcrStatus] = useState<OcrAvailability | null>(null);
  const [isInstallingOcr, setIsInstallingOcr] = useState(false);
  const [isRebuilding, setIsRebuilding] = useState(false);
  const [isReprocessingAll, setIsReprocessingAll] = useState(false);

  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const status = await service.getOcrStatus();
        if (active) setOcrStatus(status);
      } catch {
        // Non-fatal diagnostics fetch.
      }
    })();
    return () => {
      active = false;
    };
  }, [service]);

  const handleConfirmExport = async () => {
    setConfirmExport(false);
    setIsBackupBusy(true);
    try {
      const res = await service.exportPortableBackup();
      if (res) {
        setStatusMessage(
          `Exported unencrypted portable backup v${res.formatVersion}: ${res.itemCount} items (${res.fileCount} files, ${formatBytes(res.archiveSizeBytes)}) -> ${res.destinationLabel}.`,
        );
      }
    } catch (err) {
      setStatusMessage(
        err instanceof Error ? err.message : "Could not export library.",
      );
    } finally {
      setIsBackupBusy(false);
    }
  };

  const handleConfirmRestore = async () => {
    setConfirmRestore(false);
    setIsBackupBusy(true);
    try {
      const res = await service.restorePortableBackup();
      if (res) {
        const warnText =
          res.warnings.length > 0 ? ` Note: ${res.warnings.join(" ")}` : "";
        setStatusMessage(
          `Restored ${res.itemCount} items (${res.fileCount} files, ${res.rebuiltFtsCount} indexed) into new library "${res.restoredLibraryLabel}". Existing live library was not modified.${warnText}`,
        );
      }
    } catch (err) {
      setStatusMessage(
        err instanceof Error ? err.message : "Could not restore backup.",
      );
    } finally {
      setIsBackupBusy(false);
    }
  };

  const handleRebuildIndex = async () => {
    setIsRebuilding(true);
    try {
      const count = await service.rebuildSearchIndex();
      setStatusMessage(
        `Search index rebuilt cleanly (${count} ${count === 1 ? "item" : "items"} indexed).`,
      );
    } catch (err) {
      setStatusMessage(
        err instanceof Error ? err.message : "Could not rebuild search index.",
      );
    } finally {
      setIsRebuilding(false);
    }
  };

  const handleInstallOcr = async () => {
    setIsInstallingOcr(true);
    try {
      const result = await service.installTesseractOcr();
      setOcrStatus(result.availability);
      setStatusMessage(result.message);
    } catch (err) {
      setStatusMessage(
        err instanceof Error ? err.message : "Could not install Tesseract OCR.",
      );
    } finally {
      setIsInstallingOcr(false);
    }
  };

  const handleReprocessIncomplete = async () => {
    setIsReprocessingAll(true);
    try {
      const batch = onStartReprocessIncomplete
        ? await onStartReprocessIncomplete()
        : await service.reprocessIncompleteItems();
      if (batch) {
        setStatusMessage(
          `Queued ${batch.totalCount} partial/failed ${batch.totalCount === 1 ? "item" : "items"} for offline OCR & classification in the background.`,
        );
      } else {
        setStatusMessage(
          "All managed items are already processed (no partial or failed items found).",
        );
      }
    } catch (err) {
      setStatusMessage(
        err instanceof Error ? err.message : "Could not queue reprocessing.",
      );
    } finally {
      setIsReprocessingAll(false);
    }
  };

  return (
    <div className="space-y-5">
      <div className="border-b border-border pb-3">
        <h1 className="text-xl font-bold tracking-tight">Settings</h1>
        <p className="mt-0.5 text-xs text-muted">
          Windows XP appearance, local storage, language preferences, and
          portable backups.
        </p>
      </div>

      {statusMessage ? (
        <div
          role="status"
          aria-live="polite"
          className="rounded-[3px] border border-border-strong bg-accent/60 px-3.5 py-2 text-xs text-accent-foreground"
        >
          {statusMessage}
        </div>
      ) : null}

      {/* Appearance — Preserved 3-Card Layout Styled as Windows XP Display Properties */}
      <Card className="space-y-3.5 p-4">
        <div>
          <h2 className="text-xs font-bold tracking-wide text-foreground uppercase">
            Appearance
          </h2>
          <p className="mt-0.5 text-xs text-muted">
            Classic Windows XP Luna Blue (Light) and Royale Noir (Dark) color
            schemes.
          </p>
        </div>
        <div
          className="grid grid-cols-1 gap-3 sm:grid-cols-3"
          role="radiogroup"
          aria-label="Theme"
        >
          {THEME_OPTIONS.map(({ mode, label, subtitle, Icon }) => {
            const selected = settings.theme === mode;
            return (
              <button
                key={mode}
                type="button"
                role="radio"
                aria-checked={selected}
                aria-label={label}
                onClick={() => onUpdateSettings({ theme: mode })}
                className={cn(
                  "flex cursor-pointer flex-col gap-2.5 rounded-[4px] border p-3 text-left transition-shadow",
                  selected
                    ? "border-primary bg-accent/50 shadow-[inset_0_0_0_2px_var(--xp-btn-hover-glow)]"
                    : "xp-btn",
                )}
              >
                {/* Authentic Miniature Windows XP Window Preview */}
                <div
                  aria-hidden="true"
                  className={cn(
                    "overflow-hidden rounded-[4px] border shadow-xs",
                    mode === "dark"
                      ? "border-[#4b5a78] bg-[#1b1e24]"
                      : mode === "light"
                        ? "border-[#00359b] bg-[#ece9d8]"
                        : "border-[#3a4a6b] bg-gradient-to-r from-[#ece9d8] via-[#ece9d8] to-[#1b1e24]",
                  )}
                >
                  {/* Mini XP Titlebar */}
                  <div
                    className={cn(
                      "flex h-3.5 items-center justify-between px-1.5",
                      mode === "dark"
                        ? "bg-gradient-to-b from-[#4c566a] to-[#181c24]"
                        : mode === "light"
                          ? "bg-gradient-to-b from-[#2f8bff] to-[#0044c2]"
                          : "bg-gradient-to-r from-[#0053e1] to-[#242c3b]",
                    )}
                  >
                    <span className="h-1 w-8 rounded-full bg-white/80" />
                    <span className="h-2 w-2 rounded-[1px] border border-white/70 bg-[#d9452c]" />
                  </div>
                  {/* Mini XP Explorer Body */}
                  <div className="flex h-10 gap-1.5 p-1.5">
                    <div
                      className={cn(
                        "h-full w-6 rounded-[2px]",
                        mode === "dark"
                          ? "bg-[#27344e]"
                          : mode === "light"
                            ? "bg-[#7ba2e7]"
                            : "bg-[#5a7ec2]",
                      )}
                    />
                    <div className="flex flex-1 flex-col justify-center gap-1">
                      <div
                        className={cn(
                          "h-1.5 w-3/4 rounded-[1px]",
                          mode === "dark"
                            ? "bg-[#e6eeff]"
                            : mode === "light"
                              ? "bg-[#0a46a8]"
                              : "bg-[#4f72b8]",
                        )}
                      />
                      <div
                        className={cn(
                          "h-1.5 w-1/2 rounded-[1px]",
                          mode === "dark" ? "bg-[#627391]" : "bg-[#aca899]",
                        )}
                      />
                    </div>
                  </div>
                </div>

                <div className="flex items-center justify-between">
                  <div>
                    <span className="inline-flex items-center gap-1.5 text-xs font-bold text-foreground">
                      <Icon
                        className="h-3.5 w-3.5 text-primary"
                        aria-hidden="true"
                      />
                      <span>{label}</span>
                    </span>
                    <p aria-hidden="true" className="text-[11px] text-muted">
                      {subtitle}
                    </p>
                  </div>
                  <span
                    aria-hidden="true"
                    className={cn(
                      "flex h-3.5 w-3.5 items-center justify-center rounded-full border",
                      selected
                        ? "border-primary bg-surface"
                        : "border-border-strong bg-surface",
                    )}
                  >
                    {selected ? (
                      <span className="h-2 w-2 rounded-full bg-success" />
                    ) : null}
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      </Card>

      {/* Storage & Privacy */}
      <Card className="space-y-3.5 p-4">
        <div className="flex items-center gap-2">
          <HardDrive className="h-4 w-4 text-primary" aria-hidden="true" />
          <h2 className="text-xs font-bold tracking-wide uppercase">
            Local storage
          </h2>
        </div>
        <p className="xp-field break-all px-2.5 py-1.5 font-mono text-[11px] text-muted">
          {settings.storagePathDisplay}
        </p>
        <p className="text-xs text-muted tabular-nums">
          Managed library size:{" "}
          <strong className="font-bold text-foreground">
            {formatBytes(settings.estimatedStorageBytes)}
          </strong>
        </p>
        <div className="max-w-xs space-y-1">
          <label
            htmlFor="max-file-mb-select"
            className="block text-[11px] font-bold text-muted"
          >
            Max file size per import
          </label>
          <Select
            id="max-file-mb-select"
            value={settings.maxImportFileMb}
            onChange={(e) =>
              onUpdateSettings({
                maxImportFileMb: Number(e.target.value),
              })
            }
          >
            <option value={25}>25 MB</option>
            <option value={50}>50 MB (default)</option>
            <option value={100}>100 MB</option>
            <option value={250}>250 MB</option>
          </Select>
        </div>
        <div className="rounded-[3px] border border-border bg-surface-subtle p-3 text-xs text-muted">
          <div className="flex items-center gap-1.5 font-bold text-foreground">
            <Shield className="h-3.5 w-3.5 text-primary" aria-hidden="true" />
            <span>Privacy &amp; security boundaries</span>
          </div>
          <p className="mt-1 leading-relaxed">
            No account, telemetry, or required network access. Files are
            protected by your OS user account permissions only; MVP does not
            claim an encrypted vault. Removing an item deletes the managed copy
            and derived preview cache only—prior backups, SQLite WAL/free pages,
            and OS caches may still retain copies (no forensic secure-erasure
            claim).
          </p>
        </div>
      </Card>

      {/* Text Recognition Language & Concurrency */}
      <Card className="space-y-3.5 p-4">
        <div>
          <h2 className="text-xs font-bold tracking-wide uppercase">
            Text reading language
          </h2>
          <p className="mt-0.5 text-xs text-muted">
            Used by local Tesseract text recognition on images and scanned PDFs.
          </p>
        </div>
        <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
          <div className="space-y-1">
            <label
              htmlFor="ocr-lang-select"
              className="block text-[11px] font-bold text-muted"
            >
              Text reading language
            </label>
            <Select
              id="ocr-lang-select"
              value={settings.ocrLanguage}
              onChange={(e) =>
                onUpdateSettings({
                  ocrLanguage: e.target.value as OcrLanguagePreference,
                })
              }
            >
              <option value="eng">English (default)</option>
              <option value="eng+fil">English + Filipino (experimental)</option>
            </Select>
          </div>

          <div className="space-y-1">
            <label
              htmlFor="concurrency-profile-select"
              className="block text-[11px] font-bold text-muted"
            >
              Background processing concurrency
            </label>
            <Select
              id="concurrency-profile-select"
              value={settings.concurrencyProfile}
              onChange={(e) =>
                onUpdateSettings({
                  concurrencyProfile: e.target.value as ConcurrencyProfile,
                })
              }
            >
              <option value="auto">Auto (based on CPU cores)</option>
              <option value="low">Low (1 worker — lower memory/CPU)</option>
              <option value="balanced">Balanced (up to 4 workers)</option>
            </Select>
          </div>
        </div>
      </Card>

      {/* Portable Backup & Restore */}
      <Card className="space-y-3 p-4">
        <div>
          <h2 className="text-xs font-bold tracking-wide uppercase">
            Portable backup &amp; restore
          </h2>
          <p className="mt-0.5 text-xs text-muted">
            Export your managed copies, notes, links, and metadata into a
            portable ZIP archive, or restore a backup into a new library.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="primary"
            onClick={() => setConfirmExport(true)}
            disabled={isBackupBusy}
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{isBackupBusy ? "Working…" : "Export library"}</span>
          </Button>
          <Button
            variant="secondary"
            onClick={() => setConfirmRestore(true)}
            disabled={isBackupBusy}
          >
            <ArchiveRestore className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Import backup</span>
          </Button>
        </div>
      </Card>

      {/* Expandable Diagnostics & Maintenance */}
      <Card className="p-4">
        <button
          type="button"
          aria-expanded={showDiagnostics}
          onClick={() => setShowDiagnostics((v) => !v)}
          className="flex w-full cursor-pointer items-center justify-between text-xs font-bold text-foreground uppercase"
        >
          <span>Diagnostics &amp; index maintenance</span>
          {showDiagnostics ? (
            <ChevronUp className="h-4 w-4 text-muted" aria-hidden="true" />
          ) : (
            <ChevronDown className="h-4 w-4 text-muted" aria-hidden="true" />
          )}
        </button>

        {showDiagnostics ? (
          <div className="mt-3 space-y-3 border-t border-border pt-3 text-xs text-muted">
            <p>
              Runtime mode:{" "}
              <strong className="font-bold text-foreground">
                {settings.isMockMode
                  ? "Synthetic in-memory test service"
                  : "Local SQLite + FTS5 desktop backend"}
              </strong>
            </p>
            {ocrStatus ? (
              <p>
                Local OCR engine:{" "}
                <strong className="font-bold text-foreground">
                  {ocrStatus.engineAvailable
                    ? `Available (${ocrStatus.engineSource}; languages: ${ocrStatus.availableLanguages.join(", ") || "none"})`
                    : "Not installed locally (filename search still works)"}
                </strong>
              </p>
            ) : null}

            <div className="flex flex-wrap gap-2">
              {ocrStatus && !ocrStatus.engineAvailable ? (
                <Button
                  size="sm"
                  variant="primary"
                  onClick={handleInstallOcr}
                  disabled={isInstallingOcr}
                >
                  <Download className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>
                    {isInstallingOcr
                      ? "Installing Tesseract OCR…"
                      : "Install Tesseract OCR"}
                  </span>
                </Button>
              ) : null}
              <Button
                size="sm"
                variant="secondary"
                onClick={handleReprocessIncomplete}
                disabled={isReprocessingAll}
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                <span>
                  {isReprocessingAll
                    ? "Queuing…"
                    : "Reprocess partial / failed items"}
                </span>
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onClick={handleRebuildIndex}
                disabled={isRebuilding}
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                <span>
                  {isRebuilding ? "Rebuilding…" : "Rebuild search index"}
                </span>
              </Button>
              <Button size="sm" variant="secondary" onClick={onReopenWelcome}>
                Show Welcome screen
              </Button>
              {settings.isMockMode ? (
                <>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={async () => {
                      await onResetDemo("populated");
                      setStatusMessage(
                        "Reset to populated synthetic fixtures.",
                      );
                    }}
                  >
                    <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Load sample fixtures</span>
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={async () => {
                      await onResetDemo("empty");
                      setStatusMessage("Cleared library to empty state.");
                    }}
                  >
                    Switch to empty library
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={onSimulateLibraryError}
                  >
                    Preview library error state
                  </Button>
                </>
              ) : null}
            </div>
          </div>
        ) : null}
      </Card>

      {/* Unencrypted Export Confirmation Dialog */}
      <Dialog
        open={confirmExport}
        title="Export unencrypted backup?"
        description="Plain portable exports are NOT encrypted. Store the resulting ZIP file in a location you trust."
        onClose={() => setConfirmExport(false)}
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirmExport(false)}>
              Cancel
            </Button>
            <Button onClick={handleConfirmExport}>
              Understand &amp; export ZIP
            </Button>
          </>
        }
      >
        <div className="flex items-start gap-2 rounded-[3px] border border-warning/40 bg-warning-bg p-3 text-xs text-warning">
          <AlertTriangle
            className="mt-0.5 h-4 w-4 shrink-0"
            aria-hidden="true"
          />
          <span className="leading-relaxed">
            Exported ZIP archives contain readable copies of your managed files,
            notes, links, metadata, and SHA-256 checksums (Portable Format v1,
            unencrypted). No host absolute paths, logs, or transient caches are
            included.
          </span>
        </div>
      </Dialog>

      {/* Restore Confirmation Dialog */}
      <Dialog
        open={confirmRestore}
        title="Import backup into a new library"
        description="Restoring a backup validates paths, manifest schema, and SHA-256 checksums, then restores into a separate new library without overwriting your live library."
        onClose={() => setConfirmRestore(false)}
        footer={
          <>
            <Button
              variant="secondary"
              onClick={() => setConfirmRestore(false)}
            >
              Cancel
            </Button>
            <Button onClick={handleConfirmRestore}>
              Choose ZIP &amp; restore
            </Button>
          </>
        }
      >
        <p className="text-xs text-muted">
          If checksum verification fails or the archive is tampered with,
          staging is cleaned up automatically and your existing library remains
          untouched.
        </p>
      </Dialog>
    </div>
  );
}
