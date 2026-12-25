# Stack and dependency decisions

| Layer | Selected direction |
|---|---|
| Desktop | Tauri v2 |
| UI | React + TypeScript strict + Vite |
| Styling | Tailwind CSS + shadcn/ui + Lucide |
| Backend | Rust stable, Tokio for orchestration |
| Metadata | SQLite, parameterized access, migrations |
| Search | SQLite FTS5/BM25 + custom Rust normalization/ranking |
| OCR | Local Tesseract (including bundled or installed language data) |
| PDF | Evaluate Rust or native adapter for text extraction and rasterization |
| DOCX | Bounded ZIP/XML parser or maintained equivalent |
| Image processing | Maintained image decoder, limits and EXIF stripping in thumbnails |
| Dedup | SHA-256 (P0), perceptual hash (P1) |
| Testing | Rust built-in tests, Vitest, React Testing Library; evaluate Tauri-compatible desktop E2E |
| Backup | ZIP with versioned manifest, checksums and validation |

During Phase 01 verify current official docs, platform packaging, transitive licenses, supported APIs, maintenance and version compatibility. Select exact crates/packages only then; pin lockfiles. Verify FTS5 support in chosen SQLite build. Do not use generative AI, remote OCR, embeddings, model servers, or external paid APIs. Existing local OCR language data is explicitly allowed. Avoid claiming that deterministic keyword search understands arbitrary language.

Conditional: Tantivy only after FTS5 benchmark; encryption crate/key management only after threat model and security review.

## Phase 01 dependency and license evaluation

### Phase 01 starter dependencies (installed and locked in Phase 01)

| Area | Selected package / crate | License | Notes and rejected alternatives |
|---|---|---|---|
| Package manager | `pnpm` (lockfile `pnpm-lock.yaml`) | MIT | Installed locally and avoids Windows PowerShell `npm.ps1` execution policy restrictions. Rejected `yarn` (not installed). |
| Desktop framework | `tauri` v2, `@tauri-apps/api`, `@tauri-apps/cli` | MIT OR Apache-2.0 | Mandated local-first desktop runtime with WebView2 on Windows. |
| Frontend runtime | `react`, `react-dom`, `typescript` (`strict: true`), `vite`, `@vitejs/plugin-react` | MIT | Standard React + strict TypeScript + Vite toolchain. |
| Styling and UI | `tailwindcss` v4, `@tailwindcss/vite`, `shadcn/ui` (CSS-first config), `lucide-react`, `clsx`, `tailwind-merge`, `class-variance-authority` | MIT / ISC | Local-only styling with no external font or CDN requests. Rejected Tailwind v3 PostCSS setup in favor of official Tailwind v4 Vite plugin. |
| Frontend QA | `eslint`, `@eslint/js`, `typescript-eslint`, `eslint-plugin-react-hooks`, `eslint-plugin-react-refresh`, `prettier`, `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom`, `@testing-library/user-event` | MIT | Offline-capable formatting, linting, type-checking, and component tests. |
| Rust toolchain QA | `rustfmt`, `clippy`, built-in `cargo test` | MIT OR Apache-2.0 | Standard Rust quality gates (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`). |

### Evaluated downstream dependencies (deferred to Phases 03–06)

| Area | Selected direction | License & notice requirements | Rejected alternatives |
|---|---|---|---|
| SQLite + FTS5 | `rusqlite` with `bundled` feature (`libsqlite3-sys`) | `rusqlite`: MIT; SQLite amalgamation (including FTS5): Public Domain | `bundled` compiles SQLite from amalgamation with FTS5 enabled by default and avoids host DLL mismatch. Rejected `sqlx` (unnecessary async/compile-time DB overhead for embedded SQLite) and `tantivy` (deferred per ADR-004 until FTS5 benchmark evidence warrants it). |
| Local OCR | Local Tesseract CLI (`tesseract-x86_64-pc-windows-msvc.exe` + required DLLs) via Tauri sidecar + bundled `tessdata_fast` (`eng.traineddata`, evaluate `fil.traineddata`) using `--oem 1` | Apache-2.0 (engine + `tessdata_fast`); must include Apache-2.0 license and attribution notices in distribution | Process isolation prevents native C++ crashes from bringing down the app and simplifies timeouts/cancellation. Rejected `leptess` / direct C++ FFI linking (fragile Windows MSVC builds, no crash isolation). |
| PDF extraction & rasterization | `pdfium-render` binding to bundled `pdfium.dll` (text extraction + bounded-DPI page rasterization for scanned PDFs) | `pdfium-render`: MIT OR Apache-2.0; PDFium binary: BSD-3-Clause + Chromium third-party license notices | Handles both complex digital PDF text and scanned-page rasterization. Rejected pure-Rust `lopdf` / `pdf-extract` alone because they cannot rasterize scanned PDFs for OCR. |
| DOCX extraction | Bounded `zip` + `quick-xml` (pure Rust) | `zip`: MIT; `quick-xml`: MIT | Allows strict bounds on entry count, uncompressed bytes, path traversal, and disables macros/external entities. Rejected heavy DOCX authoring crates. |
| Image decoding & hashing | `image` (with explicit pixel/allocation `Limits`) + `sha2` | MIT OR Apache-2.0 | Maintained pure-Rust crates; thumbnail re-encoding strips EXIF metadata. |
| Desktop E2E | `tauri-driver` + WebdriverIO (`@wdio/tauri-service`) + `msedgedriver` matching host Edge/WebView2 version | MIT / Apache-2.0 | Official Tauri v2 Windows WebDriver path; requires matching `msedgedriver` version, with manual checklist fallback if host Edge auto-updates ahead of driver. |
