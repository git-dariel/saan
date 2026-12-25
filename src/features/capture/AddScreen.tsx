import { useEffect, useState, type FormEvent } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  FilePlus2,
  FolderInput,
  Link2,
  RotateCcw,
  StickyNote,
  Upload,
  XCircle,
} from "lucide-react";
import { StatusBadge } from "@/components/ItemMeta";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Input } from "@/components/ui/Input";
import { Textarea } from "@/components/ui/Textarea";
import { formatBytes } from "@/lib/formatters";
import type {
  CreateNoteOrUrlInput,
  OrganizerService,
} from "@/lib/services/organizerService";
import type {
  BatchProgressSnapshot,
  CommitImportFailure,
  ExclusionReason,
  ImportPreview,
} from "@/lib/types/domain";

export interface AddScreenProps {
  service: OrganizerService;
  onSaveNoteOrUrl: (input: CreateNoteOrUrlInput) => Promise<void>;
  onLibraryChanged: () => Promise<void>;
  onDone: () => void;
}

function exclusionLabel(reason: ExclusionReason): string {
  switch (reason) {
    case "unsupported_type":
      return "Unsupported file type";
    case "symlink_skipped":
      return "Symlink skipped for safety";
    case "outside_selected_root":
      return "Outside selected folder";
    case "size_limit_exceeded":
      return "Exceeds file size limit";
    case "unreadable_or_missing":
      return "File unreadable or missing";
    case "scan_limit_reached":
      return "Folder file-count limit reached";
  }
}

export function AddScreen({
  service,
  onSaveNoteOrUrl,
  onLibraryChanged,
  onDone,
}: AddScreenProps) {
  const [tab, setTab] = useState<"files" | "note" | "url">("files");
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [successMessage, setSuccessMessage] = useState<string | null>(null);

  const [isScanning, setIsScanning] = useState(false);
  const [isCommitting, setIsCommitting] = useState(false);
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [activeBatch, setActiveBatch] = useState<BatchProgressSnapshot | null>(
    null,
  );
  const [skippedDuplicatesNote, setSkippedDuplicatesNote] = useState<number>(0);
  const [commitFailures, setCommitFailures] = useState<CommitImportFailure[]>(
    [],
  );

  useEffect(() => {
    let mounted = true;
    let unsubscribe: (() => void) | null = null;

    (async () => {
      try {
        const recent = await service.listRecentImportBatches();
        if (mounted && recent.length > 0 && recent[0]) {
          setActiveBatch(recent[0]);
        }
      } catch {
        // Ignore initial batch load failure cleanly.
      }

      unsubscribe = await service.subscribeBatchProgress((snapshot) => {
        if (!mounted) return;
        setActiveBatch(snapshot);
        void onLibraryChanged();
      });
    })();

    return () => {
      mounted = false;
      if (unsubscribe) unsubscribe();
    };
  }, [service, onLibraryChanged]);

  const handleSaveText = async (event: FormEvent) => {
    event.preventDefault();
    setError(null);
    setSuccessMessage(null);
    try {
      await onSaveNoteOrUrl({
        kind: tab === "url" ? "url" : "note",
        title,
        content,
      });
      setTitle("");
      setContent("");
      setSuccessMessage(
        tab === "url"
          ? "Link saved as plain text (no network fetch performed)."
          : "Note saved to your local library.",
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not save item.");
    }
  };

  const handlePickFiles = async () => {
    setError(null);
    setSuccessMessage(null);
    setIsScanning(true);
    try {
      const nextPreview = await service.pickAndPreviewFiles();
      if (nextPreview) {
        setPreview(nextPreview);
      }
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Could not open file picker.",
      );
    } finally {
      setIsScanning(false);
    }
  };

  const handlePickFolder = async () => {
    setError(null);
    setSuccessMessage(null);
    setIsScanning(true);
    try {
      const nextPreview = await service.pickAndPreviewFolder();
      if (nextPreview) {
        setPreview(nextPreview);
      }
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Could not open folder picker.",
      );
    } finally {
      setIsScanning(false);
    }
  };

  const handleDiscardPreview = async () => {
    if (!preview) return;
    const id = preview.previewId;
    setPreview(null);
    try {
      await service.discardImportPreview(id);
    } catch {
      // Safe to ignore if already expired.
    }
  };

  const handleConfirmImport = async () => {
    if (!preview) return;
    setError(null);
    setIsCommitting(true);
    try {
      const result = await service.commitImportPreview(preview.previewId);
      setPreview(null);
      setSkippedDuplicatesNote(result.skippedDuplicates);
      setCommitFailures(result.failures);
      if (result.batch) {
        setActiveBatch(result.batch);
      }
      await onLibraryChanged();
      if (result.importedItemIds.length === 0 && result.skippedDuplicates > 0) {
        setSuccessMessage(
          `Skipped ${result.skippedDuplicates} exact duplicate ${result.skippedDuplicates === 1 ? "file" : "files"}. Originals untouched.`,
        );
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : "Import failed.");
    } finally {
      setIsCommitting(false);
    }
  };

  const handleCancelBatch = async () => {
    if (!activeBatch) return;
    try {
      const updated = await service.cancelImportBatch(activeBatch.batchId);
      setActiveBatch(updated);
      await onLibraryChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not cancel batch.");
    }
  };

  const handleRetryBatch = async () => {
    if (!activeBatch) return;
    try {
      const updated = await service.retryImportBatch(activeBatch.batchId);
      setActiveBatch(updated);
      await onLibraryChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not retry items.");
    }
  };

  const actionablePreviewCount = preview
    ? preview.supportedFiles.filter((f) => !f.isDuplicate).length
    : 0;

  const doneCount = activeBatch
    ? activeBatch.readyCount + activeBatch.partialCount
    : 0;
  const retryableCount = activeBatch
    ? activeBatch.failedCount + activeBatch.cancelledCount
    : 0;
  const inFlightCount = activeBatch
    ? activeBatch.queuedCount + activeBatch.processingCount
    : 0;
  const progressPct =
    activeBatch && activeBatch.totalCount > 0
      ? Math.round((doneCount / activeBatch.totalCount) * 100)
      : 0;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3 border-b border-border pb-3">
        <div>
          <h1 className="text-xl font-bold tracking-tight">Add items</h1>
          <p className="mt-0.5 text-xs text-muted">
            Import files or a folder into managed local copies, or save a note
            or link. Originals are never modified or deleted.
          </p>
        </div>
        <Button variant="secondary" onClick={onDone}>
          Back to library
        </Button>
      </div>

      {/* Authentic Windows XP Property Sheet Tabs */}
      <div>
        <div
          role="tablist"
          aria-label="Capture method"
          className="flex flex-wrap gap-1 pl-1"
        >
          {(
            [
              { id: "files", label: "Files & Folder", icon: Upload },
              { id: "note", label: "Paste Note", icon: StickyNote },
              { id: "url", label: "Save Link", icon: Link2 },
            ] as const
          ).map(({ id, label, icon: Icon }) => {
            const selected = tab === id;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={selected}
                onClick={() => {
                  setTab(id);
                  setError(null);
                  setSuccessMessage(null);
                }}
                className={
                  selected
                    ? "xp-tab-active inline-flex cursor-pointer items-center gap-1.5 px-3.5 py-1.5 text-xs font-bold"
                    : "xp-tab inline-flex cursor-pointer items-center gap-1.5 px-3.5 py-1.5 text-xs font-medium"
                }
              >
                <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{label}</span>
              </button>
            );
          })}
        </div>

        {tab === "files" ? (
          <Card className="space-y-4 rounded-tl-none p-5">
            <div className="rounded-[3px] border border-dashed border-border-strong bg-surface-subtle px-5 py-7 text-center">
              <div className="mx-auto flex h-10 w-10 items-center justify-center rounded-[4px] border border-border-strong bg-accent text-accent-foreground">
                <FolderInput className="h-5 w-5" aria-hidden="true" />
              </div>
              <h2 className="mt-3 text-sm font-bold">
                Choose files or a folder to preview before importing
              </h2>
              <p className="mx-auto mt-1 max-w-md text-xs text-muted">
                Symlinks, unsupported file types, and exact duplicates are
                detected automatically before copying.
              </p>
              <div className="mt-3 flex flex-wrap justify-center gap-1.5">
                {["PNG", "JPEG", "PDF", "DOCX", "TXT", "MD"].map((fmt) => (
                  <span
                    key={fmt}
                    className="rounded-[2px] border border-border bg-surface px-2 py-0.5 font-mono text-[11px] text-muted"
                  >
                    {fmt}
                  </span>
                ))}
              </div>
              <div className="mt-4 flex flex-wrap justify-center gap-2">
                <Button
                  onClick={handlePickFiles}
                  disabled={isScanning || isCommitting}
                >
                  <FilePlus2 className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{isScanning ? "Scanning…" : "Choose files"}</span>
                </Button>
                <Button
                  variant="secondary"
                  onClick={handlePickFolder}
                  disabled={isScanning || isCommitting}
                >
                  <FolderInput className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Choose folder</span>
                </Button>
              </div>
            </div>

            {error ? (
              <p
                role="alert"
                className="rounded-[3px] border border-danger/40 bg-danger-bg px-3 py-2 text-xs text-danger"
              >
                {error}
              </p>
            ) : null}

            {successMessage ? (
              <p
                role="status"
                className="flex items-center gap-2 rounded-[3px] border border-success/40 bg-success-bg px-3 py-2 text-xs text-success"
              >
                <CheckCircle2 className="h-4 w-4 shrink-0" aria-hidden="true" />
                <span>{successMessage}</span>
              </p>
            ) : null}

            {preview ? (
              <section
                aria-label="Import preview"
                className="space-y-3 rounded-[3px] border border-border bg-surface-subtle p-4"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h3 className="text-xs font-bold tabular-nums">
                      Import preview: {preview.totalSupportedCount} supported{" "}
                      {preview.totalSupportedCount === 1 ? "file" : "files"} ·{" "}
                      {formatBytes(preview.totalSupportedBytes)}
                    </h3>
                    <p className="text-[11px] text-muted">
                      {preview.sourceLabel}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {preview.duplicateCount > 0 ? (
                      <Badge tone="warning">
                        {preview.duplicateCount} exact{" "}
                        {preview.duplicateCount === 1
                          ? "duplicate"
                          : "duplicates"}{" "}
                        (will skip)
                      </Badge>
                    ) : null}
                    {preview.excludedCount > 0 ? (
                      <Badge tone="neutral">
                        {preview.excludedCount} skipped
                      </Badge>
                    ) : null}
                  </div>
                </div>

                {preview.supportedFiles.length > 0 ? (
                  <ul className="max-h-52 divide-y divide-border overflow-y-auto rounded-[2px] border border-border-strong bg-surface text-xs">
                    {preview.supportedFiles.map((entry, idx) => (
                      <li
                        key={`${entry.displayName}-${idx}`}
                        className="flex items-center justify-between gap-2 px-3 py-1.5"
                      >
                        <span className="truncate font-medium">
                          {entry.displayName}
                        </span>
                        <span className="flex shrink-0 items-center gap-2 text-[11px] tabular-nums text-muted">
                          {entry.isDuplicate ? (
                            <Badge tone="warning">Duplicate</Badge>
                          ) : null}
                          <span>{formatBytes(entry.sizeBytes)}</span>
                        </span>
                      </li>
                    ))}
                  </ul>
                ) : null}

                {preview.exclusions.length > 0 ? (
                  <div className="rounded-[3px] border border-warning/40 bg-warning-bg p-3 text-xs text-warning">
                    <p className="flex items-center gap-1.5 font-semibold">
                      <AlertTriangle
                        className="h-3.5 w-3.5"
                        aria-hidden="true"
                      />
                      <span>
                        Skipped items ({preview.exclusions.length}) — originals
                        untouched:
                      </span>
                    </p>
                    <ul className="mt-1.5 list-disc space-y-0.5 pl-5">
                      {preview.exclusions.slice(0, 8).map((ex, idx) => (
                        <li key={`${ex.displayName}-${idx}`}>
                          <code>{ex.displayName}</code> —{" "}
                          {exclusionLabel(ex.reason)}
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}

                <div className="flex flex-wrap gap-2">
                  <Button
                    onClick={handleConfirmImport}
                    disabled={isCommitting || actionablePreviewCount === 0}
                  >
                    {isCommitting
                      ? "Copying…"
                      : `Confirm import (${actionablePreviewCount} ${actionablePreviewCount === 1 ? "file" : "files"})`}
                  </Button>
                  <Button
                    variant="secondary"
                    onClick={handleDiscardPreview}
                    disabled={isCommitting}
                  >
                    Cancel
                  </Button>
                </div>
              </section>
            ) : null}

            {commitFailures.length > 0 ? (
              <div
                role="alert"
                className="rounded-[3px] border border-danger/40 bg-danger-bg p-3 text-xs text-danger"
              >
                <p className="font-semibold">
                  {commitFailures.length} file(s) could not be copied:
                </p>
                <ul className="mt-1 list-disc pl-5">
                  {commitFailures.map((f, idx) => (
                    <li key={`${f.displayName}-${idx}`}>
                      <code>{f.displayName}</code>: {f.message}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}

            {activeBatch ? (
              <section
                aria-label="Import progress"
                className="space-y-3 rounded-[3px] border border-border bg-surface-subtle p-4"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h3 className="text-xs font-bold tabular-nums">
                      Import progress: {doneCount} of {activeBatch.totalCount}{" "}
                      finished
                    </h3>
                    <p className="text-[11px] text-muted">
                      Count-based progress only (no invented ETA). Items are
                      immediately searchable by filename while background jobs
                      run.
                      {skippedDuplicatesNote > 0
                        ? ` (${skippedDuplicatesNote} duplicate skipped.)`
                        : ""}
                    </p>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {retryableCount > 0 ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={handleRetryBatch}
                      >
                        <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>Retry failed ({retryableCount})</span>
                      </Button>
                    ) : null}
                    {inFlightCount > 0 && !activeBatch.cancelled ? (
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={handleCancelBatch}
                      >
                        <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>Cancel remaining</span>
                      </Button>
                    ) : null}
                  </div>
                </div>

                {/* Classic Windows XP Green Segmented Progress Bar */}
                <div className="xp-progress-track w-full">
                  <div
                    className="xp-progress-bar transition-all duration-200"
                    style={{ width: `${progressPct}%` }}
                  />
                </div>

                <ul className="max-h-60 divide-y divide-border overflow-y-auto rounded-[2px] border border-border-strong bg-surface">
                  {activeBatch.items.map((item) => (
                    <li
                      key={item.jobId}
                      className="flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 text-xs"
                    >
                      <div className="min-w-0">
                        <p className="truncate font-medium">{item.name}</p>
                        {item.detail ? (
                          <p className="text-[11px] text-muted">
                            {item.detail}
                          </p>
                        ) : null}
                      </div>
                      <StatusBadge status={item.state} />
                    </li>
                  ))}
                </ul>
              </section>
            ) : null}
          </Card>
        ) : (
          <Card className="rounded-tl-none p-5">
            <form onSubmit={handleSaveText} className="space-y-4">
              <div className="space-y-1">
                <label
                  htmlFor="capture-title"
                  className="block text-xs font-bold"
                >
                  Title{" "}
                  <span className="font-normal text-muted">(optional)</span>
                </label>
                <Input
                  id="capture-title"
                  value={title}
                  onChange={(event) => setTitle(event.target.value)}
                  placeholder={
                    tab === "url"
                      ? "e.g., City library renewal guide"
                      : "e.g., Wi-Fi router reset instructions"
                  }
                />
              </div>

              <div className="space-y-1">
                <label
                  htmlFor="capture-content"
                  className="block text-xs font-bold"
                >
                  {tab === "url" ? "Link URL and optional notes" : "Note text"}
                </label>
                <Textarea
                  id="capture-content"
                  rows={5}
                  value={content}
                  onChange={(event) => setContent(event.target.value)}
                  placeholder={
                    tab === "url"
                      ? "https://example.invalid/article — saved as text only; never fetched automatically"
                      : "Paste or type any information you want to find later…"
                  }
                />
                {tab === "url" ? (
                  <p className="text-[11px] text-muted">
                    Privacy guarantee: links are stored as plain text only. The
                    app does not fetch web pages in the background.
                  </p>
                ) : null}
              </div>

              {error ? (
                <p
                  role="alert"
                  className="rounded-[3px] border border-danger/40 bg-danger-bg px-3 py-2 text-xs text-danger"
                >
                  {error}
                </p>
              ) : null}
              {successMessage ? (
                <p
                  role="status"
                  className="flex items-center gap-2 rounded-[3px] border border-success/40 bg-success-bg px-3 py-2 text-xs text-success"
                >
                  <CheckCircle2
                    className="h-4 w-4 shrink-0"
                    aria-hidden="true"
                  />
                  <span>{successMessage}</span>
                </p>
              ) : null}

              <div className="flex flex-wrap gap-2">
                <Button type="submit">
                  {tab === "url" ? "Save link" : "Save note"}
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => {
                    setTitle("");
                    setContent("");
                    setError(null);
                  }}
                >
                  Clear
                </Button>
              </div>
            </form>
          </Card>
        )}
      </div>
    </div>
  );
}
