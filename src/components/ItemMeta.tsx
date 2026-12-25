import {
  FileImage,
  FileText,
  FileType2,
  Globe,
  StickyNote,
} from "lucide-react";
import { Badge } from "@/components/ui/Badge";
import type { ItemKind, ItemStatus } from "@/lib/types/domain";

export function ItemKindIcon({
  kind,
  className = "h-4 w-4",
}: {
  kind: ItemKind;
  className?: string;
}) {
  switch (kind) {
    case "image":
      return <FileImage className={className} aria-hidden="true" />;
    case "pdf":
      return <FileType2 className={className} aria-hidden="true" />;
    case "docx":
    case "text":
      return <FileText className={className} aria-hidden="true" />;
    case "note":
      return <StickyNote className={className} aria-hidden="true" />;
    case "url":
      return <Globe className={className} aria-hidden="true" />;
  }
}

export function StatusBadge({ status }: { status: ItemStatus }) {
  switch (status) {
    case "ready":
      return (
        <Badge tone="success">
          <span
            className="h-1.5 w-1.5 rounded-full bg-success"
            aria-hidden="true"
          />
          Ready
        </Badge>
      );
    case "queued":
      return (
        <Badge tone="neutral">
          <span
            className="h-1.5 w-1.5 rounded-full bg-muted"
            aria-hidden="true"
          />
          Waiting
        </Badge>
      );
    case "processing":
      return (
        <Badge tone="accent">
          <span
            className="h-1.5 w-1.5 rounded-full bg-accent-foreground"
            aria-hidden="true"
          />
          Reading…
        </Badge>
      );
    case "partial":
      return (
        <Badge tone="warning">
          <span
            className="h-1.5 w-1.5 rounded-full bg-warning"
            aria-hidden="true"
          />
          Partial text
        </Badge>
      );
    case "failed":
      return (
        <Badge tone="danger">
          <span
            className="h-1.5 w-1.5 rounded-full bg-danger"
            aria-hidden="true"
          />
          Name only
        </Badge>
      );
    case "cancelled":
      return (
        <Badge tone="neutral">
          <span
            className="h-1.5 w-1.5 rounded-full bg-muted"
            aria-hidden="true"
          />
          Cancelled
        </Badge>
      );
  }
}
