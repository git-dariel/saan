import fs from "node:fs";
import path from "node:path";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import App from "./App";
import { MockOrganizerService } from "@/lib/services/mockOrganizerService";

function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, "");
  const r = Number.parseInt(clean.slice(0, 2), 16);
  const g = Number.parseInt(clean.slice(2, 4), 16);
  const b = Number.parseInt(clean.slice(4, 6), 16);
  return [r, g, b];
}

function relativeLuminance(hex: string): number {
  const [r, g, b] = parseHexRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(fgHex: string, bgHex: string): number {
  const l1 = relativeLuminance(fgHex);
  const l2 = relativeLuminance(bgHex);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

function extractCssVars(cssBlock: string): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const match of cssBlock.matchAll(
    /--([a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;/g,
  )) {
    if (match[1] && match[2]) {
      vars[match[1]] = match[2];
    }
  }
  return vars;
}

describe("Phase 09 accessibility, WCAG AA contrast, keyboard, and reduced motion", () => {
  it("verifies WCAG AA (>= 4.5:1) contrast for all Light and Dark theme text pairs and reduced motion CSS", () => {
    const css = fs.readFileSync(
      path.resolve(process.cwd(), "src/index.css"),
      "utf8",
    );

    expect(css).toContain("@media (prefers-reduced-motion: reduce)");
    expect(css).toContain("*:focus-visible");

    const lightMatch = css.match(/:root\s*\{([\s\S]*?)\}/);
    const darkMatch = css.match(/:root\[data-theme="dark"\]\s*\{([\s\S]*?)\}/);
    expect(lightMatch?.[1]).toBeTruthy();
    expect(darkMatch?.[1]).toBeTruthy();

    const light = extractCssVars(lightMatch![1]!);
    const dark = extractCssVars(darkMatch![1]!);

    const requiredPairs: Array<[string, string, string]> = [
      ["fg", "bg", "body text on background"],
      ["fg", "surface", "body text on surface"],
      ["fg-muted", "bg", "muted text on background"],
      ["fg-muted", "surface", "muted text on surface"],
      ["primary-fg", "primary", "primary button text"],
      ["accent-fg", "accent", "accent badge text"],
      ["danger", "danger-bg", "danger alert text"],
      ["warning", "warning-bg", "warning notice text"],
      ["success", "success-bg", "success status text"],
    ];

    for (const [themeName, palette] of [
      ["light", light],
      ["dark", dark],
    ] as const) {
      for (const [fgKey, bgKey, label] of requiredPairs) {
        const fg = palette[fgKey];
        const bg = palette[bgKey];
        expect(fg, `${themeName} missing --${fgKey}`).toBeTruthy();
        expect(bg, `${themeName} missing --${bgKey}`).toBeTruthy();
        const ratio = contrastRatio(fg!, bg!);
        expect(
          ratio,
          `${themeName} ${label} (--${fgKey} ${fg} on --${bgKey} ${bg}) contrast ${ratio.toFixed(2)} < 4.5`,
        ).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it("exposes skip-to-content link, landmarks, and Escape-key dialog dismissal", async () => {
    const user = userEvent.setup();
    render(
      <App service={new MockOrganizerService({ onboardingCompleted: true })} />,
    );

    await screen.findByRole("heading", { name: "Home" });

    // Skip link & main landmark exist.
    expect(
      screen.getByRole("link", { name: /Skip to main content/i }),
    ).toHaveAttribute("href", "#main-content");
    expect(screen.getByRole("main")).toHaveAttribute("id", "main-content");
    expect(
      screen.getByRole("complementary", { name: /Primary navigation/i }),
    ).toBeInTheDocument();

    // Open a dialog in Settings and verify Escape closes it cleanly.
    await user.click(screen.getAllByRole("button", { name: /Settings/i })[0]!);
    await screen.findByRole("heading", { name: "Settings" });
    await user.click(screen.getByRole("button", { name: /Export library/i }));
    const dialog = await screen.findByRole("dialog", {
      name: /Export unencrypted backup\?/i,
    });
    expect(dialog).toHaveAttribute("aria-modal", "true");

    await user.keyboard("{Escape}");
    expect(
      screen.queryByRole("dialog", { name: /Export unencrypted backup\?/i }),
    ).not.toBeInTheDocument();
  });
});
