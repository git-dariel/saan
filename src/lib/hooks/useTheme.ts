import { useEffect } from "react";
import type { ThemePreference } from "@/lib/types/domain";

export function useTheme(preference: ThemePreference) {
  useEffect(() => {
    const root = document.documentElement;
    const media =
      typeof window !== "undefined" && typeof window.matchMedia === "function"
        ? window.matchMedia("(prefers-color-scheme: dark)")
        : null;

    const apply = () => {
      const resolved =
        preference === "system"
          ? media?.matches
            ? "dark"
            : "light"
          : preference;
      root.dataset.theme = resolved;
    };

    apply();
    if (preference === "system" && media) {
      media.addEventListener("change", apply);
      return () => media.removeEventListener("change", apply);
    }
    return undefined;
  }, [preference]);
}
