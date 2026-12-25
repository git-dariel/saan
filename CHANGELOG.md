# Changelog

All notable changes to **Saan** (`saan.`) are documented here.

## [0.1.0] — 2026-12-26

### Added
- **Local-First Desktop Architecture (Tauri v2 + Rust + SQLite FTS5):** Zero accounts, zero cloud sync, zero telemetry, narrow `core:default` capability, restrictive CSP, and parameterized transactional SQLite migrations.
- **Non-Destructive Capture & Background Jobs:** Multi-file and folder import preview with symlink safety, unsupported/oversize filtering, and SHA-256 exact duplicate detection; offline Note & Link capture; bounded Tokio worker pool with cancel, retry, crash/restart recovery, and persistent cross-page progress bar.
- **Extraction, Local Tesseract OCR & Deterministic Rules:** TXT/MD, bounded DOCX (`zip` + `quick-xml`), digital PDF (`lopdf` with password-protected detection), silent local Tesseract OCR (`v5.4.0`), one-click onboarding/Settings Tesseract installer via `winget`, one-click batch reprocessing, deterministic rule categories/tags, and literal field provenance while preserving manual user overrides.
- **Deterministic Offline Search (`Ctrl+K`):** SQLite FTS5 + BM25 weighting, phrase queries, typo tolerance, Unicode diacritic folding, curated English/Filipino (*Taglish*) synonyms, numeric amount filters, snippets, and match-reason badges (15.10 ms warm p95 across 10,000 records on reference Windows 11 hardware).
- **Library, Details & Portable Backup v1:** Exact SQLite full-library category counts, paginated Library, EXIF-stripped PNG previews, OS-confirmed open, single-item export, and Portable Format v1 ZIP export/restore with streaming SHA-256 verification and isolated restore directory.
- **Saan Brand & Windows XP UI:** Original minimalist SVG logo (`saan.`), Windows XP Luna Blue (Light) & Royale Noir (Dark) themes with verified WCAG AA (≥ 4.5:1) contrast, fixed Explorer Task Pane sidebar, and accessible Radix dialogs.
- **Windows NSIS Installer:** Per-user non-destructive installer (`Saan_0.1.0_x64-setup.exe`, unsigned) with bundled `THIRD_PARTY_NOTICES.md`, User Guide, Privacy/Limitations statement, and SHA-256 checksums.
