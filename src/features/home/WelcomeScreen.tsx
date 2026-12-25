import { useCallback, useEffect, useState } from "react";
import {
  ArrowRight,
  CheckCircle2,
  Download,
  FileCheck2,
  HardDrive,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
} from "lucide-react";
import { SaanMark, SaanWordmark } from "@/components/SaanLogo";
import { Badge } from "@/components/ui/Badge";
import { Button } from "@/components/ui/Button";
import type { OrganizerService } from "@/lib/services/organizerService";
import type { OcrAvailability } from "@/lib/types/domain";

export interface WelcomeScreenProps {
  service: OrganizerService;
  storagePathDisplay: string;
  onGetStarted: (mode: "populated" | "empty") => void;
  onStartAndAdd: () => void;
}

export function WelcomeScreen({
  service,
  storagePathDisplay,
  onGetStarted,
  onStartAndAdd,
}: WelcomeScreenProps) {
  const [ocrStatus, setOcrStatus] = useState<OcrAvailability | null>(null);
  const [isCheckingOcr, setIsCheckingOcr] = useState(true);
  const [isInstallingOcr, setIsInstallingOcr] = useState(false);
  const [installMessage, setInstallMessage] = useState<string | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);

  const checkOcr = useCallback(async () => {
    setIsCheckingOcr(true);
    try {
      const status = await service.getOcrStatus();
      setOcrStatus(status);
    } catch {
      // Non-fatal during onboarding.
    } finally {
      setIsCheckingOcr(false);
    }
  }, [service]);

  useEffect(() => {
    void checkOcr();
  }, [checkOcr]);

  const handleInstallTesseract = async () => {
    setIsInstallingOcr(true);
    setInstallError(null);
    setInstallMessage(null);
    try {
      const result = await service.installTesseractOcr();
      setOcrStatus(result.availability);
      if (result.installed) {
        setInstallMessage(result.message);
      } else {
        setInstallError(result.message);
      }
    } catch (err) {
      setInstallError(
        err instanceof Error
          ? err.message
          : "Could not install Tesseract OCR automatically.",
      );
    } finally {
      setIsInstallingOcr(false);
    }
  };

  return (
    <main className="flex min-h-screen items-center justify-center bg-background p-4 sm:p-6">
      <div className="xp-window w-full max-w-2xl overflow-hidden bg-background text-foreground">
        {/* Windows XP Setup Wizard Titlebar */}
        <div className="xp-titlebar flex items-center gap-2 px-3.5 py-2">
          <SaanMark variant="inverse" className="h-4 w-4" />
          <span className="flex items-center gap-1.5 text-sm font-bold tracking-tight text-white">
            <SaanWordmark className="text-sm text-white" />
            <span>— Setup</span>
          </span>
        </div>

        <div className="space-y-4 bg-surface p-5 sm:p-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <SaanMark className="h-9 w-9" />
              <div>
                <p className="leading-none">
                  <SaanWordmark className="text-xl text-foreground" />
                </p>
                <p className="mt-0.5 text-xs text-muted">
                  Find what you&apos;ve saved.
                </p>
              </div>
            </div>
            <Badge tone="accent">
              <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Local-only · No account required</span>
            </Badge>
          </div>

          <div>
            <h1 className="text-xl font-bold tracking-tight sm:text-2xl">
              Find what you already saved, without organizing it first
            </h1>
            <p className="mt-1.5 text-sm leading-relaxed text-muted">
              Capture screenshots, receipts, PDFs, documents, notes, and links
              in one private workspace on your computer. Your original files are
              never modified or deleted.
            </p>
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <div className="rounded-[3px] border border-border bg-surface-subtle p-3">
              <ShieldCheck
                className="h-4 w-4 text-primary"
                aria-hidden="true"
              />
              <p className="mt-1.5 text-xs font-bold">100% offline</p>
              <p className="mt-0.5 text-xs text-muted">
                No sign-in, cloud backend, or tracking.
              </p>
            </div>
            <div className="rounded-[3px] border border-border bg-surface-subtle p-3">
              <FileCheck2 className="h-4 w-4 text-primary" aria-hidden="true" />
              <p className="mt-1.5 text-xs font-bold">Originals safe</p>
              <p className="mt-0.5 text-xs text-muted">
                Managed copies leave source files untouched.
              </p>
            </div>
            <div className="rounded-[3px] border border-border bg-surface-subtle p-3">
              <Search className="h-4 w-4 text-primary" aria-hidden="true" />
              <p className="mt-1.5 text-xs font-bold">Instant search</p>
              <p className="mt-0.5 text-xs text-muted">
                Fast keyword, typo, and Taglish search.
              </p>
            </div>
          </div>

          {/* Local Prerequisites & One-Click Tesseract OCR Installer */}
          <section
            aria-label="Local prerequisites"
            className="space-y-2.5 rounded-[3px] border border-border-strong bg-surface-subtle p-3.5 text-xs"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="font-bold text-foreground">
                Local prerequisites (offline text reading)
              </p>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => void checkOcr()}
                disabled={isCheckingOcr || isInstallingOcr}
              >
                <RefreshCw className="h-3 w-3" aria-hidden="true" />
                <span>{isCheckingOcr ? "Checking…" : "Re-check"}</span>
              </Button>
            </div>

            <div className="divide-y divide-border rounded-[2px] border border-border bg-surface">
              <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                <div>
                  <p className="font-semibold text-foreground">
                    SQLite + FTS5 local index
                  </p>
                  <p className="text-[11px] text-muted">
                    Bundled offline database for instant search &amp; metadata.
                  </p>
                </div>
                <Badge tone="success">
                  <CheckCircle2 className="h-3 w-3" aria-hidden="true" />
                  <span>Built-in</span>
                </Badge>
              </div>

              <div className="space-y-2 px-3 py-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <p className="font-semibold text-foreground">
                      Tesseract OCR (offline image &amp; receipt reader)
                    </p>
                    <p className="text-[11px] text-muted">
                      {ocrStatus?.engineAvailable
                        ? `Detected locally (${ocrStatus.engineSource}; languages: ${ocrStatus.availableLanguages.join(", ") || "eng"}).`
                        : "Required to read text inside screenshots & photos offline. Filename search still works without it."}
                    </p>
                  </div>
                  {isCheckingOcr && !ocrStatus ? (
                    <Badge tone="neutral">Checking…</Badge>
                  ) : ocrStatus?.engineAvailable ? (
                    <Badge tone="success">
                      <CheckCircle2 className="h-3 w-3" aria-hidden="true" />
                      <span>Installed</span>
                    </Badge>
                  ) : (
                    <Badge tone="warning">Not installed</Badge>
                  )}
                </div>

                {!ocrStatus?.engineAvailable ? (
                  <div className="space-y-2 pt-0.5">
                    <div className="flex flex-wrap items-center gap-2">
                      <Button
                        size="sm"
                        variant="primary"
                        onClick={handleInstallTesseract}
                        disabled={isInstallingOcr}
                      >
                        <Download className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>
                          {isInstallingOcr
                            ? "Installing Tesseract OCR…"
                            : "Install Tesseract OCR"}
                        </span>
                      </Button>
                      <span className="text-[11px] text-muted">
                        Official open-source UB-Mannheim package (Apache-2.0)
                        via Windows winget — only runs when clicked.
                      </span>
                    </div>

                    {isInstallingOcr ? (
                      <div
                        className="xp-progress-track w-full"
                        role="status"
                        aria-live="polite"
                      >
                        <div className="xp-progress-bar w-2/3 animate-pulse" />
                      </div>
                    ) : null}
                  </div>
                ) : null}

                {installMessage ? (
                  <p
                    role="status"
                    className="rounded-[2px] border border-success/40 bg-success-bg px-2.5 py-1.5 text-[11px] text-success"
                  >
                    {installMessage}
                  </p>
                ) : null}

                {installError ? (
                  <p
                    role="alert"
                    className="rounded-[2px] border border-danger/40 bg-danger-bg px-2.5 py-1.5 text-[11px] text-danger"
                  >
                    {installError}
                  </p>
                ) : null}
              </div>
            </div>
          </section>

          <div className="rounded-[3px] border border-border bg-surface-subtle p-3 text-xs">
            <div className="flex items-start gap-2.5">
              <HardDrive
                className="mt-0.5 h-4 w-4 shrink-0 text-primary"
                aria-hidden="true"
              />
              <div>
                <p className="font-bold text-foreground">
                  Where your library lives
                </p>
                <p className="mt-0.5 break-all font-mono text-[11px] text-muted">
                  {storagePathDisplay}
                </p>
              </div>
            </div>
          </div>
        </div>

        {/* Classic XP Wizard Footer Strip */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border bg-background px-5 py-3">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => onGetStarted("empty")}
            disabled={isInstallingOcr}
          >
            Start with empty library
          </Button>
          <div className="flex flex-wrap gap-2">
            <Button
              variant="secondary"
              onClick={onStartAndAdd}
              disabled={isInstallingOcr}
            >
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Add first item</span>
            </Button>
            <Button
              onClick={() => onGetStarted("populated")}
              disabled={isInstallingOcr}
            >
              <span>Get started</span>
              <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
          </div>
        </div>
      </div>
    </main>
  );
}
