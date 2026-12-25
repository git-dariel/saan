# Saan — UX specification

## Brand identity

- **Product name:** Saan (inspired by the Filipino word *"Saan"*, meaning *"Where"*)
- **Wordmark:** `saan.` (clean lowercase sans-serif rendered with bundled `Inter Variable`)
- **Tagline:** Find what you've saved.
- **Logo mark:** Minimalist geometric search lens enclosing a centered discovery pinpoint (`public/saan-logo.svg`, `src/components/SaanLogo.tsx`, and regenerated `src-tauri/icons/*`), adapting cleanly across Light and Dark modes.

## Principle

Capture, find, use. Organizing is optional and automatic suggestions are correctable.

## Navigation

Desktop sidebar: Home, Library, Search, Settings; globally visible Add button and search. Add is an action, not a required navigation destination. Use familiar words, not OCR/indexing jargon in normal UI. UI may display technical details behind expandable diagnostics.

## Screen flows

| Screen | Content/actions | Empty/error behavior |
|---|---|---|
| Welcome | Clear benefit, local-only badge, Get started | No sign-in; skip import |
| Home | Global search, Add, recent items, simple type/category shortcuts | One clear Add action |
| Add | Drop/pick files, folder, paste note/link; preview count, storage and duplicates | Unsupported item explained; cancel preserves originals |
| Import progress | Per-item state, count, cancel, retry failed | Partial success visible; navigation remains available |
| Library | Search/filter/sort, item title/type/thumbnail/status; list/grid optional | Empty with Add; filter reset |
| Search | Focused input, results, matched snippets and filters | No results with suggestions, clear filters; never fabricate |
| Details | Original preview/open, text snippet, category correction, note/edit title, export/remove | Unsupported preview: open with OS after confirmation |
| Settings | Storage usage/path, theme, OCR language, import preferences, backup/restore, diagnostics | Clear storage/security limitations |

## User journeys

- Screenshot: Add → choose file → save → processing happens in background → searchable.
- Bulk import: Add → choose folder → preview count/size and exclusions → confirm → progress → review failures.
- Search: open search (or Ctrl+K) → enter keywords → view ranked results → open original.
- Correct category: item detail → category → select → save, with undo if practical.
- Portable backup: Settings → Export library → choose destination → confirm unencrypted notice → progress → summary.
- Restore: Settings → Import backup → validate → preview conflicts → restore to a new library or explicit merge later (new library in MVP).

## Interaction rules

Target common capture/retrieval in 1–3 meaningful actions after entering the app, excluding OS dialogs. Show files immediately as searchable by name while content processing continues. No required title/tag/category. Never show an invented ETA. Use count-based progress; cancellation leaves completed items intact. Confirmation for removing managed copies and exporting sensitive material. No false status indicators.

## Visual direction

Approved **Windows XP** visual direction: Light mode uses **Windows XP Luna Blue** (canvas `#ECE9D8`, content surfaces `#FFFFFF`, Explorer Task Pane blue gradient `#7BA2E7`→`#6375D6`, Luna Royal Blue `#0A46A8` primary/titlebar chrome, steel-blue `#7F9DB9` control borders, beveled pushbuttons with warm `#FDD889` hover highlight, and muted text `#4A4A4A`). Dark mode uses **Windows XP Royale Noir** (canvas `#1B1E24`, surfaces `#242832`, dark steel-blue task pane, Royale primary `#1F54BA` with `#FFFFFF` ink, and muted text `#B4BCCB`). Classic desktop typography (`Tahoma` / `Trebuchet MS` / `Segoe UI` with bundled offline Inter fallback), Lucide icons, fixed non-scrolling sidebar, no redundant desktop top search bar (`Ctrl+K` shortcut preserved), and authentic XP titlebars, property-sheet tabs, segmented green progress bars, and dialogs. Verify WCAG AA contrast (≥ 4.5:1) in both themes automatically. Desktop first, responsive at narrow widths. Keyboard focus visible; Ctrl+K search, accessible focus-trapped dialogs, screen-reader names, reduced motion, clear text labels.
