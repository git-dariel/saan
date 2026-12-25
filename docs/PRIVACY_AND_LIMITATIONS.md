# Saan — Privacy Statement & Known Limitations (`v0.1.0`)

## Privacy Statement

1. **Local-first, zero accounts, zero telemetry:** Saan requires no account, sign-in, cloud server, analytics, or crash-reporting service. All indexing, classification, and search execute locally on your PC.
2. **Zero background network transfers:** Saan never uploads your files, notes, searches, or metadata. Saved links are stored strictly as plain text and are never fetched automatically.
   - *Explicit user-initiated exception:* Clicking **Install Tesseract OCR** on the Setup screen or in Settings runs Windows `winget` to download the official open-source `UB-Mannheim.TesseractOCR` (Apache-2.0) installer. Nothing downloads unless you click that button.
3. **Originals remain untouched:** Importing files or folders copies supported files into Saan's private managed directory. Saan never modifies, renames, moves, or deletes your original source files.
4. **Private local storage & OS permissions:** Your library is stored inside your Windows user profile (`%LOCALAPPDATA%\com.local.personalinfoorganizer\library\`), protected by your OS user account permissions.
5. **No sensitive data in error messages:** Diagnostic errors are redacted to strip host file paths and raw personal text.

---

## Honest Limitations (MVP `v0.1.0`)

- **No encrypted vault in MVP:** Local files and the SQLite database rely on your Windows account permissions (and BitLocker/device encryption if enabled on your PC). Saan `v0.1.0` does **not** claim an encrypted vault.
- **Plain portable backups are unencrypted:** Exported `saan-backup-v1.zip` archives contain readable copies of your files, notes, links, and metadata. Store backup ZIPs in a trusted location.
- **No forensic secure-erasure claim:** Removing an item deletes Saan's managed copy, database row, FTS entry, and derived preview cache, while leaving your original source file untouched. Prior backup ZIPs, SQLite WAL/free pages, and OS caches may still retain historical bytes.
- **Deterministic offline search (not generative AI):** Search uses SQLite FTS5, BM25 field weighting, typo distance, curated English/Filipino synonyms, and explicit numeric filters. It does not use an LLM, embeddings, or cloud AI, and will never fabricate answers or extracted fields.
- **Local OCR prerequisites:** Image OCR requires local Tesseract (`tesseract.exe` + `eng.traineddata`). Digital PDFs extract text natively, while scanned image-only PDFs additionally require local `pdftoppm` (`PDFTOPPM_PATH` or `PATH`); if unavailable, items stay honestly marked and remain searchable by filename.
- **Restore creates a separate library directory:** Restoring a portable backup writes into `<app_local_data_dir>\restored_libraries\restored-library-<id>` so your live library is never overwritten. Switching between multiple libraries in the UI is deferred to post-MVP.
- **Unsigned Windows installer (`v0.1.0`):** The NSIS installer built in Phase 10 is **unsigned** (no Authenticode code-signing certificate applied yet). Windows SmartScreen may warn on unverified machines until signed.
