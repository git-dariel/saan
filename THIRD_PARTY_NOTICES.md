# Third-Party Notices — Saan (`v0.1.0`)

Saan is built with open-source libraries and tools. All runtime components run locally on your Windows PC without cloud services, telemetry, or remote AI APIs.

## Bundled Rust & Desktop Dependencies

| Component | Purpose | License |
|---|---|---|
| **Tauri v2** (`tauri`, `tauri-build`, `tauri-plugin-dialog`, `tauri-plugin-opener`) | Desktop shell, native dialogs, OS opener | MIT OR Apache-2.0 |
| **SQLite + FTS5** (compiled via `rusqlite` `0.44` `bundled`) | Local relational database & full-text search index | Public Domain (SQLite) / MIT (`rusqlite`) |
| **Tokio** (`1.x`) | Bounded background worker runtime | MIT |
| **Serde / serde_json** | Typed IPC and manifest serialization | MIT OR Apache-2.0 |
| **image** (`0.25`) | Bounded image decoding & EXIF-stripped PNG previews | MIT OR Apache-2.0 |
| **lopdf** (`0.48`) | Digital PDF text extraction & encryption detection | MIT |
| **zip** (`9.x`) & **quick-xml** (`0.42`) | Bounded DOCX extraction & Portable Backup v1 ZIP | MIT |
| **sha2** (`0.11`), **uuid**, **time**, **regex**, **unicode-normalization**, **thiserror**, **base64** | Streaming SHA-256 deduplication/checksums, normalization, error handling | MIT OR Apache-2.0 |

## Bundled Frontend Dependencies

| Component | Purpose | License |
|---|---|---|
| **React / React DOM** (`19.x`) | Desktop UI renderer | MIT |
| **Tailwind CSS** (`4.x`), **class-variance-authority**, **clsx**, **tailwind-merge** | Local offline styling & component variants | MIT |
| **@radix-ui/react-dialog** (`1.3.6`) | Accessible focus-trapped dialogs | MIT |
| **@fontsource-variable/inter** (`6.0.0`) | Bundled offline Inter Variable typeface (zero CDN requests) | OFL-1.1 / MIT |
| **lucide-react** (`0.511.0`) | Vector UI icons | ISC |
| **@tauri-apps/api** (`2.5.0`) | Typed IPC bridge to Rust backend | MIT OR Apache-2.0 |

## Optional Local OCR Engine (User-Installed)

| Component | Purpose | License |
|---|---|---|
| **Tesseract OCR** (`UB-Mannheim.TesseractOCR` `5.4.0`, optional user-initiated install via Windows `winget`) | Local offline text recognition for images and receipts | Apache-2.0 |
| **Tesseract `tessdata_fast` (`eng.traineddata`, optional `fil.traineddata`)** | Offline OCR language data | Apache-2.0 |

> **Apache-2.0 Notice:** Tesseract OCR and its traineddata files are licensed under the Apache License, Version 2.0 (<https://www.apache.org/licenses/LICENSE-2.0>). Saan does not modify Tesseract; it invokes the local binary in an isolated child process only on user-imported files.

## System Runtime

- **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11; installed automatically by the Tauri NSIS bootstrapper on Windows 10 systems where WebView2 is missing).
