<div align="center">
  <img src="public/saan-logo.svg" alt="Saan logo" width="88" height="88" />

  <h1>saan.</h1>

  <p><strong>Find what you've saved.</strong></p>

  <p>
    A local-first Windows desktop organizer inspired by the Filipino word <em>"Saan"</em> ("Where") — capture, index, search, and export screenshots, receipts, PDFs, documents, notes, and links with no accounts, no cloud database, and no generative AI.
  </p>

  <p>
    <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
    <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black" alt="React 19" />
    <img src="https://img.shields.io/badge/TypeScript-5-3178C6?style=flat-square&logo=typescript&logoColor=white" alt="TypeScript 5" />
    <img src="https://img.shields.io/badge/Tailwind_CSS-4-06B6D4?style=flat-square&logo=tailwindcss&logoColor=white" alt="Tailwind CSS 4" />
    <img src="https://img.shields.io/badge/Rust-Stable-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/SQLite-FTS5-003B57?style=flat-square&logo=sqlite&logoColor=white" alt="SQLite FTS5" />
    <img src="https://img.shields.io/badge/Offline-Ready-16651A?style=flat-square" alt="Offline Ready" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-0A46A8?style=flat-square" alt="MIT License" /></a>
  </p>

  <p>
    <a href="https://github.com/git-dariel/saan/releases/latest"><strong>Download for Windows (v0.1.0)</strong></a>
    &nbsp;·&nbsp;
    <a href="docs/USER_GUIDE.md">User Guide</a>
    &nbsp;·&nbsp;
    <a href="docs/RELEASE_NOTES_v0.1.0.md">Release Notes</a>
    &nbsp;·&nbsp;
    <a href="docs/PRIVACY_AND_LIMITATIONS.md">Privacy &amp; Limitations</a>
  </p>
</div>

---

## Overview

**Saan** is built for everyday people who save screenshots, receipts, warranties, PDFs, Word documents, notes, and links across cluttered folders—and simply want to find them again in seconds without manually renaming or organizing everything first.

Everything runs locally on your Windows PC using Rust, SQLite FTS5, and optional local Tesseract OCR:

- **Capture without friction** — Import files (`PNG`, `JPEG`, `PDF`, `DOCX`, `TXT`, `MD`), entire folders (with preview, symlink safety, and SHA-256 duplicate detection), quick notes, or plain-text links. **Your original files are never modified or deleted.**
- **Find anything offline (`Ctrl+K`)** — Deterministic SQLite FTS5 + BM25 search with quoted phrases, typo tolerance, Unicode diacritic folding, curated English/Filipino (*Taglish*) synonyms (e.g., `resibo` ↔ `receipt`), numeric amount filters, and match-reason badges.
- **Own your data forever** — Export and restore your managed copies, notes, links, and metadata anytime using Portable Backup Format v1 ZIP archives with streaming SHA-256 integrity checks.

---

## Download & Install (Windows 10 / 11 x64)

1. Go to the [**GitHub Releases**](https://github.com/git-dariel/saan/releases/latest) page and download **`Saan_0.1.0_x64-setup.exe`** (4.86 MiB).
2. *(Recommended)* Verify the SHA-256 checksum in PowerShell against [`docs/SHA256SUMS.txt`](docs/SHA256SUMS.txt):
   ```powershell
   Get-FileHash .\Saan_0.1.0_x64-setup.exe -Algorithm SHA256
   ```
3. Run the installer. Saan installs per-user into `%LOCALAPPDATA%\Saan` (no administrator privileges required) and stores your personal library separately so upgrading or uninstalling never deletes your saved items.
4. On first launch, you can optionally click **Install Tesseract OCR** in the Setup screen (or later in **Settings → Diagnostics**) to enable offline text reading on screenshots and receipts via Windows `winget`.

> **Unsigned Installer Notice (`v0.1.0`):** `Saan_0.1.0_x64-setup.exe` is currently an unsigned open-source release (`Authenticode: NotSigned`). Windows Defender SmartScreen may display a warning on first run; verify the SHA-256 hash above before proceeding.

---

## Key Features

- **Safe, Explicit Capture:** Multi-file and folder import preview showing supported count, total size, skipped symlinks/unsupported files, and exact SHA-256 duplicates before copying.
- **Responsive Background Processing:** Durable Tokio worker pool with bounded concurrency, live cross-page progress bar, cancel/retry controls, and crash/restart recovery.
- **Offline Extraction & Local OCR:** Extracts text from `TXT`/`MD`, bounded `DOCX` XML, digital `PDF` (with password-protected PDF detection), and images via silent local Tesseract OCR (`v5.4.0`), plus one-click batch reprocessing for partial items.
- **Correctable Automatic Organization:** Deterministic rule-based categories (`Receipts & Warranty`, `Documents`, `Study & Reference`, `Housing & Listings`, `Notes`, `Saved Links`) and literal field extraction; manual titles, categories, and tags are always preserved across reprocessing.
- **Fast Deterministic Search:** Measured at **15.10 ms warm p95** across 10,000 indexed records on Windows 11 (Intel i5-12400, 8 GB RAM) with **0 ms idle CPU**.
- **Authentic Windows XP UI (Light & Dark):** Classic **Windows XP Luna Blue** (Light) and **Windows XP Royale Noir** (Dark) themes with fixed Explorer Task Pane navigation, accessible Radix dialogs, keyboard navigation, reduced-motion support, and automated WCAG AA (≥ 4.5:1) contrast checks.
- **Portable Backup & Restore:** Export unencrypted Portable Format v1 ZIP archives (`saan-backup-v1.zip`) with SHA-256 checksums, and restore safely into a separate library directory without overwriting live data.

---

## Tech Stack

| Layer | Technology |
|---|---|
| **Desktop Shell** | Tauri v2 (narrow `core:default` capability, restrictive CSP) |
| **Frontend** | React 19, TypeScript (strict), Vite 6, Tailwind CSS v4, Radix Dialog, Lucide Icons, bundled Inter Variable |
| **Backend** | Rust stable, Tokio async job coordinator |
| **Database & Search** | Bundled SQLite + FTS5 (`rusqlite 0.44`, WAL mode, parameterized queries, transactional migrations) |
| **Document & Image Processing** | `zip` + `quick-xml` (DOCX), `lopdf` (PDF), `image` (EXIF-stripped PNG previews), local Tesseract OCR (`v5.4.0`, Apache-2.0) |
| **Testing & Quality** | `cargo test`, `cargo clippy`, `rustfmt`, Vitest, React Testing Library, ESLint, Prettier |

---

## Development Setup

### Prerequisites (Windows 10 / 11 x64)

- Visual Studio 2022 with **Desktop development with C++** (MSVC x86/x64 + Windows SDK)
- Microsoft Edge WebView2 Runtime (pre-installed on Windows 11)
- Rust stable toolchain (`rustup`, target `x86_64-pc-windows-msvc`, `rustfmt`, `clippy`)
- Node.js 20+ and `pnpm`
- *(Optional for image OCR)* Tesseract OCR (`winget install --id UB-Mannheim.TesseractOCR --exact`)

### Commands

```powershell
# Install frontend dependencies
pnpm install

# Frontend quality gates
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build

# Rust backend quality gates (from src-tauri/)
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..

# Run desktop app in development
pnpm tauri:dev

# Build Windows NSIS installer
pnpm tauri build --bundles nsis
```

---

## Privacy & Security

- Zero accounts, zero telemetry, zero remote AI/LLM calls, and zero background network requests (saved links are stored strictly as plain text).
- Original user files are never modified or deleted.
- MVP stores files under OS user-account permissions without claiming an encrypted vault or forensic secure erasure; plain portable backups are explicitly labeled unencrypted.
- See [`docs/PRIVACY_AND_LIMITATIONS.md`](docs/PRIVACY_AND_LIMITATIONS.md), [`docs/SECURITY_PRIVACY.md`](docs/SECURITY_PRIVACY.md), and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for full details.

> **Local Library Continuity:** To preserve existing user libraries without migration disruption, `src-tauri/tauri.conf.json` retains the internal identifier `com.local.personalinfoorganizer` while the app, binary (`saan.exe`), installer (`Saan_0.1.0_x64-setup.exe`), and icons are branded **Saan**.

---

## Documentation

- [User Guide](docs/USER_GUIDE.md)
- [v0.1.0 Release Notes & Checksums](docs/RELEASE_NOTES_v0.1.0.md)
- [Privacy Statement & Known Limitations](docs/PRIVACY_AND_LIMITATIONS.md)
- [Architecture Overview](docs/ARCHITECTURE.md)
- [Search Engine Design](docs/SEARCH_ENGINE.md)
- [Performance Benchmarks](docs/PERFORMANCE.md)
- [Implementation Status](plan/STATUS.md)

---

## Contributing & License

Contributions are welcome — please read [CONTRIBUTING.md](CONTRIBUTING.md) first to align with Saan's local-first, privacy, and testing guidelines.

Distributed under the [MIT License](LICENSE). Third-party notices are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
