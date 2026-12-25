# Saan — User Guide (`v0.1.0`)

**Tagline:** *Find what you've saved.*  
Inspired by the Filipino word **"Saan"** (*"Where"*), **Saan** is a local-first Windows desktop application for capturing, finding, and exporting screenshots, receipts, PDFs, Word documents, notes, and links—without creating an account or manually sorting files into folders.

---

## 1. System Requirements

- **OS:** Windows 11 (64-bit) or Windows 10 (64-bit, 1809+)
- **Runtime:** Microsoft Edge WebView2 Runtime (pre-installed on Windows 11)
- **Disk space:** ~35 MB for the application plus space for your imported managed copies
- **Optional (for reading text inside images/screenshots):** Local **Tesseract OCR** (`UB-Mannheim.TesseractOCR`, Apache-2.0), installable with one click during Setup or in **Settings → Diagnostics**

---

## 2. First Launch & Setup

1. Open **Saan**. No account, sign-in, or internet connection is required.
2. In the **Setup** screen, review **Local prerequisites (offline text reading)**:
   - **SQLite + FTS5 local index** is built in automatically.
   - **Tesseract OCR** shows **Installed** if detected locally, or **Not installed** with an optional **Install Tesseract OCR** button (which runs Windows `winget` for official `UB-Mannheim.TesseractOCR` only when you click it).
3. Click **Get started**, **Add first item**, or **Start with empty library**.

---

## 3. Capturing Information

Click **+ Add** in the fixed left Explorer pane (or **+ Add items** on Home):

- **Files & Folder:** Choose one or more files or a whole folder (`PNG`, `JPEG`, `PDF`, `DOCX`, `TXT`, `MD`).
  - Saan shows an **Import preview** listing supported files, total size, skipped symlinks/unsupported files, and exact duplicates (detected by SHA-256) *before* copying anything.
  - Clicking **Confirm import** creates managed local copies in your private library. **Your original files are never modified, moved, or deleted.**
  - Items become searchable by filename immediately while text extraction and OCR finish in the background. You can switch pages freely—a bottom status bar tracks progress across the entire app, and you can cancel or retry failed items anytime.
- **Paste Note:** Save plain-text notes (titles are optional).
- **Save Link:** Save URLs and notes as plain text only. **Saan never fetches web pages in the background.**

---

## 4. Finding What You Saved

- Press **`Ctrl+K`** from anywhere in the app, click **Search** in the left sidebar, or use the search box on **Home**.
- Supported offline search features:
  - **Keywords & quoted phrases:** e.g., `"laptop warranty"`
  - **Typo tolerance & diacritic folding:** minor typos still match saved records
  - **Curated English / Filipino (Taglish) synonyms:** e.g., searching `resibo` matches `receipt` / `invoice`; `bayad` matches `payment`
  - **Amount filters:** e.g., `apartment below 15000`
  - **Filters:** narrow by **Type**, **Category**, and **Imported date**
- Every result shows a snippet and **Why it matched** badges (title, filename, document text, category, or tag).

---

## 5. Viewing, Correcting & Managing Items

Click any item to open **Details**:

- **Copy text:** Copies extracted text (or title) to your clipboard.
- **Open with system app / Open link:** Opens the managed copy or URL with your OS default app *only after you confirm*.
- **Export copy:** Saves an individual copy of the managed file to a folder you choose.
- **Retry / Reprocess:** Re-runs text extraction/OCR without overwriting your manual edits.
- **Edit Title, Category & Tags:** Any manual title, category override, or manual tag you add is protected from automatic rule overwrites. Title and category changes include one-click **Undo**.
- **Remove from library:** Deletes only Saan's managed copy, database record, and derived thumbnail after confirmation. Your original source file remains untouched.

---

## 6. Appearance, OCR & Portable Backups (Settings)

- **Appearance:** Switch between **Light (Windows XP Luna Blue)**, **Dark (Windows XP Royale Noir)**, and **System**.
- **Local storage:** View managed storage usage and adjust the per-file import size cap (`25`–`250 MB`).
- **Text reading language & concurrency:** Choose `English` (`eng`) or `English + Filipino` (`eng+fil`), and tune background worker concurrency (`Auto`, `Low (1 worker)`, or `Balanced`).
- **Portable backup & restore:**
  - **Export library:** Creates an **unencrypted** Portable Format v1 ZIP (`saan-backup-v1.zip`) containing your managed copies, notes, links, metadata, and SHA-256 checksums (excluding SQLite WAL files, caches, and host paths). Store exported ZIPs in a location you trust.
  - **Import backup:** Validates manifest schema, path safety, and SHA-256 checksums, then restores into a separate new library directory without overwriting your live library.
- **Diagnostics & index maintenance:** Check local OCR status, install Tesseract OCR if missing, click **Reprocess partial / failed items** to OCR older screenshots in one batch, or rebuild the FTS5 search index.

---

## 7. Upgrading & Uninstalling Safely

- Saan installs per-user into `%LOCALAPPDATA%\Saan\`.
- Your personal library is stored separately under `%LOCALAPPDATA%\com.local.personalinfoorganizer\library\`.
- **Upgrading or uninstalling Saan does NOT delete your saved library.** If you ever want to remove your personal data permanently, export a backup first and manually delete that library folder.

---

## 8. Troubleshooting

| Symptom | Cause & Fix |
|---|---|
| Images show `Partial text` / *"Local Tesseract OCR is not installed"* | Install Tesseract via **Settings → Diagnostics → Install Tesseract OCR** (or **Setup**), then click **Reprocess partial / failed items** in **Library**. |
| Scanned image-only PDFs say rasterizer unavailable | Digital PDFs extract natively via `lopdf`. Scanned image-only PDFs require a local `pdftoppm` binary on `PATH` or `PDFTOPPM_PATH`; filename search still works regardless. |
| Windows Defender SmartScreen warning when running the installer | `v0.1.0` is currently an **unsigned** local release artifact. Verify the SHA-256 checksum in `RELEASE_NOTES_v0.1.0.md` before running. |
| Search feels out of sync after a crash | Open **Settings → Diagnostics & index maintenance → Rebuild search index**. |
