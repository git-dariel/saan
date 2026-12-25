import { cn } from "@/lib/utils";

export interface SaanMarkProps {
  className?: string;
  variant?: "brand" | "inverse";
}

/**
 * Minimalist Saan vector mark: a geometric search lens enclosing a centered
 * discovery pinpoint, representing effortless local retrieval ("Saan" / "Where").
 */
export function SaanMark({
  className = "h-8 w-8",
  variant = "brand",
}: SaanMarkProps) {
  const isInverse = variant === "inverse";
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 64 64"
      className={cn("shrink-0", className)}
      aria-hidden="true"
    >
      <rect
        x="2"
        y="2"
        width="60"
        height="60"
        rx="15"
        className={isInverse ? "fill-white/20" : "fill-primary"}
      />
      <rect
        x="3"
        y="3"
        width="58"
        height="58"
        rx="14"
        fill="none"
        stroke="currentColor"
        strokeOpacity={isInverse ? 0.55 : 0.22}
        strokeWidth="2"
        className={isInverse ? "text-white" : "text-primary-foreground"}
      />
      <circle
        cx="28.5"
        cy="28.5"
        r="13.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="4.75"
        className={isInverse ? "text-white" : "text-primary-foreground"}
      />
      <circle
        cx="28.5"
        cy="28.5"
        r="4.25"
        fill="currentColor"
        className={isInverse ? "text-white" : "text-primary-foreground"}
      />
      <line
        x1="38.5"
        y1="38.5"
        x2="48.5"
        y2="48.5"
        stroke="currentColor"
        strokeWidth="5.25"
        strokeLinecap="round"
        className={isInverse ? "text-white" : "text-primary-foreground"}
      />
    </svg>
  );
}

export interface SaanWordmarkProps {
  className?: string;
  dotClassName?: string;
}

/**
 * Clean lowercase sans-serif wordmark (`saan.`) using bundled Inter Variable.
 */
export function SaanWordmark({ className, dotClassName }: SaanWordmarkProps) {
  return (
    <span
      className={cn(
        "font-sans font-bold tracking-[-0.04em] lowercase",
        className,
      )}
      style={{
        fontFamily:
          '"Inter Variable", "Inter", "Segoe UI", system-ui, sans-serif',
      }}
    >
      saan
      <span className={cn("opacity-90", dotClassName)}>.</span>
    </span>
  );
}
