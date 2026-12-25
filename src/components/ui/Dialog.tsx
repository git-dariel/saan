import type { ReactNode } from "react";
import * as RadixDialog from "@radix-ui/react-dialog";
import { X } from "lucide-react";

export interface DialogProps {
  open: boolean;
  title: string;
  description?: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}

export function Dialog({
  open,
  title,
  description,
  onClose,
  children,
  footer,
}: DialogProps) {
  return (
    <RadixDialog.Root
      open={open}
      onOpenChange={(nextOpen) => {
        if (!nextOpen) onClose();
      }}
    >
      <RadixDialog.Portal>
        <RadixDialog.Overlay className="fixed inset-0 z-50 bg-black/45" />
        <RadixDialog.Content
          aria-modal="true"
          className="xp-window fixed top-1/2 left-1/2 z-50 w-[calc(100%-2rem)] max-w-lg -translate-x-1/2 -translate-y-1/2 overflow-hidden bg-background text-foreground"
        >
          {/* Classic Windows XP Glossy Blue Titlebar */}
          <div className="xp-titlebar flex items-center justify-between gap-3 px-3 py-2">
            <RadixDialog.Title className="truncate text-sm font-bold tracking-tight text-white">
              {title}
            </RadixDialog.Title>
            <RadixDialog.Close asChild>
              <button
                type="button"
                aria-label="Close dialog"
                className="xp-close-btn flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center"
              >
                <X className="h-3.5 w-3.5 stroke-[2.5]" aria-hidden="true" />
              </button>
            </RadixDialog.Close>
          </div>

          <div className="p-4">
            {description ? (
              <RadixDialog.Description className="mb-3 text-xs leading-relaxed text-muted">
                {description}
              </RadixDialog.Description>
            ) : null}
            <div>{children}</div>
          </div>

          {footer ? (
            <div className="flex flex-wrap justify-end gap-2 border-t border-border bg-surface-subtle px-4 py-2.5">
              {footer}
            </div>
          ) : null}
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  );
}
