import { useEffect, useState, type FormEvent } from "react";
import {
  ArrowLeft,
  ChevronDown,
  ChevronUp,
  Copy,
  Download,
  ExternalLink,
  Plus,
  RefreshCw,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import { ItemKindIcon, StatusBadge } from "@/components/ItemMeta";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import { Card } from "@/components/ui/Card";
import { Dialog } from "@/components/ui/Dialog";
import { Input } from "@/components/ui/Input";
import { Select } from "@/components/ui/Select";
import { formatBytes, formatShortDate, itemKindLabel } from "@/lib/formatters";
import type { OrganizerService } from "@/lib/services/organizerService";
import type {
  CategoryDefinition,
  CategoryId,
  ExtractedField,
  ItemPreviewPayload,
  LibraryItem,
  MatchReason,
} from "@/lib/types/domain";

export interface DetailsScreenProps {
  service: OrganizerService;
  item: LibraryItem;
  categories: CategoryDefinition[];
  matchReasons?: MatchReason[];
  onBack: () => void;
  onItemMutated: (updated: LibraryItem) => Promise<void>;
  onRemoveItem: (id: string) => Promise<void>;
}

export function DetailsScreen({
  service,
  item,
  categories,
  matchReasons = [],
  onBack,
  onItemMutated,
  onRemoveItem,
}: DetailsScreenProps) {
  const [titleDraft, setTitleDraft] = useState(item.displayTitle);
  const [previousTitle, setPreviousTitle] = useState<string | null>(null);
  const [previousCategory, setPreviousCategory] = useState<CategoryId | null>(
    null,
  );
  const [newTagDraft, setNewTagDraft] = useState("");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [confirmOpenExternal, setConfirmOpenExternal] = useState(false);

  const [preview, setPreview] = useState<ItemPreviewPayload | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [extractedFields, setExtractedFields] = useState<ExtractedField[]>([]);
  const [isReprocessing, setIsReprocessing] = useState(false);

  useEffect(() => {
    setTitleDraft(item.displayTitle);
  }, [item.displayTitle]);

  useEffect(() => {
    let active = true;
    setPreview(null);
    setPreviewError(null);

    (async () => {
      try {
        const [p, fields] = await Promise.all([
          service.getItemPreview(item.id),
          service.getItemExtractedFields(item.id),
        ]);
        if (!active) return;
        setPreview(p);
        setExtractedFields(fields);
      } catch (err) {
        if (!active) return;
        setPreviewError(
          err instanceof Error ? err.message : "Preview unavailable.",
        );
      }
    })();

    return () => {
      active = false;
    };
  }, [service, item.id, item.status]);

  const handleTitleSave = async (event: FormEvent) => {
    event.preventDefault();
    try {
      const prior = item.displayTitle;
      const updated = await service.updateItemTitle(item.id, titleDraft);
      setPreviousTitle(prior);
      setPreviousCategory(null);
      await onItemMutated(updated);
      setFeedback("Display title saved and search index updated.");
    } catch (err) {
      setFeedback(
        err instanceof Error ? err.message : "Could not update title.",
      );
    }
  };

  const handleUndoTitle = async () => {
    if (!previousTitle) return;
    const target = previousTitle;
    setPreviousTitle(null);
    const updated = await service.updateItemTitle(item.id, target);
    setTitleDraft(target);
    await onItemMutated(updated);
    setFeedback("Title change undone.");
  };

  const handleCategoryChange = async (nextCategory: CategoryId) => {
    setPreviousCategory(item.categoryId);
    setPreviousTitle(null);
    const updated = await service.updateItemCategory(item.id, nextCategory);
    await onItemMutated(updated);
    setFeedback("Category updated. Manual choices override automatic rules.");
  };

  const handleUndoCategory = async () => {
    if (!previousCategory) return;
    const target = previousCategory;
    setPreviousCategory(null);
    const updated = await service.updateItemCategory(item.id, target);
    await onItemMutated(updated);
    setFeedback("Category change undone.");
  };

  const handleAddTag = async (event: FormEvent) => {
    event.preventDefault();
    const trimmed = newTagDraft.trim();
    if (!trimmed) return;
    try {
      const updated = await service.addItemTag(item.id, trimmed);
      setNewTagDraft("");
      await onItemMutated(updated);
      setFeedback(`Added tag #${trimmed} and updated search index.`);
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Could not add tag.");
    }
  };

  const handleRemoveTag = async (tag: string) => {
    try {
      const updated = await service.removeItemTag(item.id, tag);
      await onItemMutated(updated);
      setFeedback(`Removed tag #${tag}.`);
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Could not remove tag.");
    }
  };

  const handleCopyText = async () => {
    const textToCopy = item.extractedText.trim() || item.displayTitle;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(textToCopy);
        setFeedback("Copied text to clipboard.");
      } else {
        setFeedback("Clipboard access is unavailable in this environment.");
      }
    } catch {
      setFeedback("Could not copy text to clipboard.");
    }
  };

  const handleExportCopy = async () => {
    try {
      const bytes = await service.exportItemCopy(item.id);
      if (bytes !== null) {
        setFeedback(`Exported a copy (${formatBytes(bytes)}).`);
      }
    } catch (err) {
      setFeedback(
        err instanceof Error ? err.message : "Could not export copy.",
      );
    }
  };

  const handleConfirmOpenExternal = async () => {
    setConfirmOpenExternal(false);
    try {
      await service.openItemWithOs(item.id);
      setFeedback("Opened with your default system application.");
    } catch (err) {
      setFeedback(err instanceof Error ? err.message : "Could not open item.");
    }
  };

  const handleReprocess = async () => {
    setIsReprocessing(true);
    try {
      await service.reprocessItem(item.id);
      const latest = await service.getItem(item.id);
      if (latest) {
        await onItemMutated(latest);
      }
      setFeedback(
        "Queued item for reprocessing. Manual title, category, and tags will be preserved.",
      );
    } catch (err) {
      setFeedback(
        err instanceof Error ? err.message : "Could not start reprocessing.",
      );
    } finally {
      setIsReprocessing(false);
    }
  };

  const handleConfirmDelete = async () => {
    setConfirmRemove(false);
    await onRemoveItem(item.id);
  };

  const canOpenExternally = item.kind !== "note";

  return (
    <div className="space-y-5">
      {/* Classic XP Explorer Action Toolbar */}
      <Card className="flex flex-wrap items-center justify-between gap-2 bg-surface-subtle px-3 py-2">
        <Button variant="secondary" size="sm" onClick={onBack}>
          <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Back</span>
        </Button>

        <div className="flex flex-wrap gap-1.5">
          <Button variant="secondary" size="sm" onClick={handleCopyText}>
            <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Copy text</span>
          </Button>
          {canOpenExternally ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setConfirmOpenExternal(true)}
            >
              <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
              <span>
                {item.kind === "url" ? "Open link" : "Open with system app"}
              </span>
            </Button>
          ) : null}
          <Button variant="secondary" size="sm" onClick={handleExportCopy}>
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Export copy</span>
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={handleReprocess}
            disabled={isReprocessing}
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{isReprocessing ? "Queuing…" : "Retry / Reprocess"}</span>
          </Button>
          <Button
            variant="danger"
            size="sm"
            onClick={() => setConfirmRemove(true)}
          >
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Remove from library</span>
          </Button>
        </div>
      </Card>

      {feedback ? (
        <div
          role="status"
          aria-live="polite"
          className="flex flex-wrap items-center justify-between gap-2 rounded-[3px] border border-border-strong bg-accent/60 px-3.5 py-2 text-xs text-accent-foreground"
        >
          <span>{feedback}</span>
          {previousCategory ? (
            <Button variant="secondary" size="sm" onClick={handleUndoCategory}>
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Undo category</span>
            </Button>
          ) : previousTitle ? (
            <Button variant="secondary" size="sm" onClick={handleUndoTitle}>
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Undo title</span>
            </Button>
          ) : null}
        </div>
      ) : null}

      <div className="grid grid-cols-1 gap-5 lg:grid-cols-3">
        {/* Preview & Extracted Text */}
        <div className="space-y-4 lg:col-span-2">
          <Card className="p-4">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="flex min-w-0 items-center gap-2.5">
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[3px] border border-border-strong bg-accent text-accent-foreground">
                  <ItemKindIcon kind={item.kind} />
                </span>
                <div className="min-w-0">
                  <h1 className="truncate text-base font-bold tracking-tight">
                    {item.displayTitle}
                  </h1>
                  <p className="truncate text-[11px] text-muted tabular-nums">
                    {itemKindLabel(item.kind)} · {item.originalName} ·{" "}
                    {formatBytes(item.sizeBytes)}
                  </p>
                </div>
              </div>
              <StatusBadge status={item.status} />
            </div>

            {matchReasons.length > 0 ? (
              <div className="mt-3 flex flex-wrap items-center gap-1.5">
                <span className="text-[11px] font-bold text-muted">
                  Why it matched:
                </span>
                {matchReasons.map((reason) => (
                  <Badge key={reason} tone="accent">
                    {reason}
                  </Badge>
                ))}
              </div>
            ) : null}

            {item.statusNote ? (
              <p className="mt-3 rounded-[3px] border border-warning/40 bg-warning-bg px-3 py-2 text-xs text-warning">
                {item.statusNote}
              </p>
            ) : null}

            <div className="mt-3.5">
              {previewError ? (
                <div className="rounded-[2px] border border-dashed border-border-strong bg-surface-subtle p-6 text-center text-xs text-muted">
                  Preview unavailable ({previewError}). Use “Open with system
                  app” after confirmation to view the original managed copy.
                </div>
              ) : preview?.previewKind === "image" && preview.dataUrl ? (
                <div className="xp-field overflow-hidden p-2.5 text-center">
                  <img
                    src={preview.dataUrl}
                    alt={`Preview of ${item.displayTitle}`}
                    className="mx-auto max-h-96 object-contain"
                  />
                </div>
              ) : preview?.previewKind === "document" ? (
                <div className="rounded-[2px] border border-dashed border-border-strong bg-surface-subtle p-6 text-center text-xs text-muted">
                  Document preview ({preview.mimeType}) is not rendered inline.
                  Read extracted text below or open with your default system
                  app.
                </div>
              ) : preview?.previewKind === "text" ? (
                <div className="rounded-[2px] border border-border bg-surface-subtle px-3.5 py-2.5 text-xs text-muted">
                  Plain-text source ({preview.mimeType})
                  {preview.truncated
                    ? " — truncated at 64 KB preview cap."
                    : ""}
                </div>
              ) : (
                <div className="rounded-[2px] border border-dashed border-border-strong bg-surface-subtle p-6 text-center text-xs text-muted">
                  Loading preview…
                </div>
              )}
            </div>
          </Card>

          <Card className="p-4">
            <h2 className="border-b border-border pb-1.5 text-xs font-bold tracking-wide text-muted uppercase">
              Saved text content
            </h2>
            <p className="mt-2.5 whitespace-pre-wrap text-xs leading-relaxed text-foreground select-text">
              {item.extractedText ||
                "No readable text was extracted for this item. It remains searchable by title and filename."}
            </p>
          </Card>

          {extractedFields.length > 0 ? (
            <Card className="p-4">
              <h2 className="border-b border-border pb-1.5 text-xs font-bold tracking-wide text-muted uppercase">
                Detected literal details (from saved text)
              </h2>
              <dl className="mt-2 divide-y divide-border text-xs">
                {extractedFields.map((f, idx) => (
                  <div
                    key={`${f.field}-${f.value}-${idx}`}
                    className="flex flex-wrap items-center justify-between gap-2 py-2"
                  >
                    <dt className="text-[11px] font-bold text-muted uppercase">
                      {f.field.replace("_", " ")}
                    </dt>
                    <dd className="font-mono text-xs text-foreground tabular-nums">
                      {f.value}
                    </dd>
                  </div>
                ))}
              </dl>
            </Card>
          ) : null}
        </div>

        {/* Metadata & Editing Inspector */}
        <div className="space-y-4">
          <Card className="space-y-4 p-4">
            <form onSubmit={handleTitleSave} className="space-y-2">
              <label
                htmlFor="detail-title-input"
                className="block text-[11px] font-bold text-muted"
              >
                Display title
              </label>
              <Input
                id="detail-title-input"
                value={titleDraft}
                onChange={(e) => setTitleDraft(e.target.value)}
                className="text-xs"
              />
              <Button type="submit" size="sm" variant="secondary">
                Save title
              </Button>
            </form>

            <div className="space-y-1.5 border-t border-border pt-3.5">
              <label
                htmlFor="detail-category-select"
                className="block text-[11px] font-bold text-muted"
              >
                Category {item.categoryOverridden ? "(Manual)" : "(Suggested)"}
              </label>
              <Select
                id="detail-category-select"
                value={item.categoryId}
                onChange={(e) =>
                  handleCategoryChange(e.target.value as CategoryId)
                }
              >
                {categories.map((cat) => (
                  <option key={cat.id} value={cat.id}>
                    {cat.label}
                  </option>
                ))}
              </Select>
            </div>

            <div className="space-y-2 border-t border-border pt-3.5">
              <p className="text-[11px] font-bold text-muted">Tags</p>
              <div className="flex flex-wrap gap-1.5">
                {item.tags.length > 0 ? (
                  item.tags.map((tag) => (
                    <span
                      key={tag}
                      className="inline-flex items-center gap-1 rounded-[3px] border border-border-strong bg-accent px-2 py-0.5 text-[11px] font-medium text-accent-foreground"
                    >
                      <span>#{tag}</span>
                      <button
                        type="button"
                        onClick={() => void handleRemoveTag(tag)}
                        aria-label={`Remove tag ${tag}`}
                        className="cursor-pointer rounded-[2px] p-0.5 text-accent-foreground hover:bg-surface/50"
                      >
                        <X className="h-3 w-3" aria-hidden="true" />
                      </button>
                    </span>
                  ))
                ) : (
                  <span className="text-xs text-muted">No tags yet</span>
                )}
              </div>
              <form onSubmit={handleAddTag} className="flex gap-1.5">
                <label htmlFor="detail-add-tag" className="sr-only">
                  Add tag
                </label>
                <Input
                  id="detail-add-tag"
                  value={newTagDraft}
                  onChange={(e) => setNewTagDraft(e.target.value)}
                  placeholder="Add tag…"
                  className="h-7 text-xs"
                />
                <Button
                  type="submit"
                  size="sm"
                  variant="secondary"
                  aria-label="Add tag"
                >
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Add</span>
                </Button>
              </form>
            </div>

            <dl className="space-y-1.5 border-t border-border pt-3.5 text-xs">
              <div className="flex justify-between gap-2">
                <dt className="text-muted">Imported</dt>
                <dd className="font-medium text-foreground tabular-nums">
                  {formatShortDate(item.importedAt)}
                </dd>
              </div>
              <div className="flex justify-between gap-2">
                <dt className="text-muted">Source</dt>
                <dd className="truncate font-medium text-foreground">
                  {item.sourceLabel ?? "Local"}
                </dd>
              </div>
            </dl>
          </Card>

          <Card className="p-3.5">
            <button
              type="button"
              aria-expanded={showDiagnostics}
              onClick={() => setShowDiagnostics((v) => !v)}
              className="flex w-full cursor-pointer items-center justify-between text-xs font-bold text-foreground"
            >
              <span>Technical diagnostics</span>
              {showDiagnostics ? (
                <ChevronUp className="h-4 w-4 text-muted" aria-hidden="true" />
              ) : (
                <ChevronDown
                  className="h-4 w-4 text-muted"
                  aria-hidden="true"
                />
              )}
            </button>
            {showDiagnostics ? (
              <dl className="mt-2.5 space-y-1 border-t border-border pt-2.5 font-mono text-[11px] text-muted">
                <div className="break-all">ID: {item.id}</div>
                <div>MIME: {item.mimeType}</div>
                <div>Status code: {item.diagnosticCode ?? "NONE"}</div>
                <div>
                  Storage:{" "}
                  {item.isMockData
                    ? "Synthetic test fixture (in-memory)"
                    : "Local SQLite + managed library"}
                </div>
              </dl>
            ) : null}
          </Card>
        </div>
      </div>

      {/* Confirm Remove Dialog */}
      <Dialog
        open={confirmRemove}
        title="Remove from library?"
        description="This removes only the app's managed copy and derived preview cache. Original source files remain untouched. Prior backup ZIPs, SQLite WAL/free pages, and OS caches may still retain data."
        onClose={() => setConfirmRemove(false)}
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirmRemove(false)}>
              Cancel
            </Button>
            <Button variant="danger" onClick={handleConfirmDelete}>
              Remove item
            </Button>
          </>
        }
      >
        <p className="text-xs text-muted">
          Item: <strong className="text-foreground">{item.displayTitle}</strong>
        </p>
      </Dialog>

      {/* Confirm Open with OS Dialog */}
      <Dialog
        open={confirmOpenExternal}
        title={
          item.kind === "url"
            ? "Open link in your default browser?"
            : "Open with your system app?"
        }
        description="Only open files or links you trust. This hands the managed copy or URL to your operating system."
        onClose={() => setConfirmOpenExternal(false)}
        footer={
          <>
            <Button
              variant="secondary"
              onClick={() => setConfirmOpenExternal(false)}
            >
              Cancel
            </Button>
            <Button onClick={handleConfirmOpenExternal}>
              {item.kind === "url" ? "Open link" : "Open file"}
            </Button>
          </>
        }
      >
        <p className="text-xs text-muted">
          Selected item:{" "}
          <code className="rounded-[2px] border border-border bg-surface px-1.5 py-0.5 text-[11px] text-foreground">
            {item.originalName}
          </code>
        </p>
      </Dialog>
    </div>
  );
}
