# Security and privacy

## Threat model

Untrusted documents, ZIPs, paths/symlinks, HTML/links, malicious filenames, compromised WebView content, accidental data leakage, interrupted writes, unauthorized local access and unsafe restore archives.

## Controls

- No required runtime network, telemetry, authentication service, remote model or cloud sync. No external fonts/scripts. Opening external links uses explicit user action through OS; never auto-fetch content.
- Minimal Tauri capabilities; allow only required windows/commands. Validate all payloads, paths, ownership and size limits. No shell command from renderer. Restrictive CSP. Treat extracted text as text; no executable HTML, scripts or macros.
- Import explicit user-selected roots; do not follow symlinks/junctions outside selection. Canonicalize paths and guard TOCTOU risks. Generated managed paths only. Never write/remove external originals.
- Validate file signatures where possible; limit parser work, decompressed bytes, page count, image pixels, job concurrency. Prefer maintained parsers and isolate risky work where practical.
- Parameterized SQL, safe query grammar, no injection through FTS. No personal text in logs; diagnostic codes only.
- Store in user-private OS app directory. No claim of encrypted vault in MVP: OS permissions alone do not protect against same-user malware or an unlocked account. Explain export is unencrypted. Add audited encryption/key management only after separate security design (P1).
- Confirm delete of managed items; cancel jobs, remove derived content and note backups may retain copies. No promise of forensic secure erasure. SQLite WAL/free pages and OS caches can retain data.
- Validate backup manifest/schema/path/checksum/limits before restore; never overwrite live library without explicit separate flow. No arbitrary archive extraction; restore into staging then new library.
- Document dependency licenses, security advisories and upgrade policy. Never use real private files in testing.

## Verification

Offline capture/search/export; network blocked test; hostile path/archive tests; malformed files; XSS-like text; log inspection; restore tamper tests; symlink/junction tests; source hashes unchanged; user consent and deletion UX.

## Phase 08 security hardening and audit summary

### Verified controls
- **CSP (`src-tauri/tauri.conf.json`):** `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: asset: http://asset.localhost; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'` — zero external network origins, zero `unsafe-eval`, zero remote scripts/fonts.
- **Capabilities (`src-tauri/capabilities/default.json`):** Scoped exclusively to `windows: ["main"]` with `permissions: ["core:default"]`. Native OS file/folder dialogs (`tauri-plugin-dialog`) and OS file/URL opener (`tauri-plugin-opener`) are invoked strictly inside validated Rust commands, never exposed directly to the WebView renderer.
- **Database & search safety:** Parameterized SQL queries throughout (`rusqlite`), strict allowlisted `ORDER BY` clauses, quoted/escaped FTS5 query builder blocking operator/SQL injection, and `PRAGMA foreign_keys = ON`.
- **Filesystem & archive safety:** UUID-based app-owned `files/<shard>/<uuid>[.<ext>]` storage; `fs::symlink_metadata` rejection of symlinks/junctions; root-escape canonicalization checks; bounded DOCX ZIP & Portable Backup v1 ZIP entry/size/traversal validation (`..`, drive letters, absolute paths rejected); streaming SHA-256 verification on both export and restore; temp-file staging + atomic rename with automatic cleanup on failure or cancellation.
- **Error & log redaction:** All IPC errors cross via `SafeErrorResponse` + `redact_diagnostic_message`, stripping host paths and suppressing raw SQL/IO strings.
- **Deletion & unencrypted MVP disclosures:** Removing an item deletes the managed copy, DB rows, FTS entry, and derived preview cache while leaving original external files untouched. UI explicitly discloses that MVP does not claim an encrypted vault or forensic secure erasure (prior backup ZIPs, SQLite WAL/free pages, and OS caches may retain copies), and plain portable backups are explicitly labeled unencrypted before export.

### Third-party dependency license inventory (MVP)
- **Rust core & Tauri v2 (`tauri`, `tauri-plugin-dialog`, `tauri-plugin-opener`, `serde`, `serde_json`, `tokio`, `thiserror`, `time`, `uuid`, `sha2`, `base64`, `regex`, `unicode-normalization`, `image`):** MIT / Apache-2.0
- **SQLite & FTS5 (`rusqlite` + `bundled` SQLite amalgamation):** MIT (`rusqlite`) + Public Domain (SQLite/FTS5)
- **Document & archive parsers (`zip`, `quick-xml`, `lopdf`):** MIT
- **Frontend (`react`, `vite`, `tailwindcss`, `lucide-react`, `vitest`, `eslint`, `prettier`):** MIT / ISC
- **Optional local OCR packaging (Phase 10):** Tesseract OCR engine and `tessdata_fast` (`eng.traineddata`, `fil.traineddata`) are licensed under **Apache-2.0** (include Apache-2.0 license text and attribution notices when bundled).
