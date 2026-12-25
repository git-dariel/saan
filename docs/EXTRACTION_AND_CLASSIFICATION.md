# Extraction and organization

## Format strategy

- PNG/JPEG: decode with maximum dimensions/pixels; local OCR; original unchanged.
- TXT/MD: bounded text decode, handle unsupported encoding with warning.
- PDF: extract native text; for pages with insufficient text, rasterize at bounded resolution and run OCR with page limits. Password-protected PDFs remain filename-searchable; do not bypass password protection.
- DOCX: read bounded ZIP/XML; reject traversal/oversize, avoid executing macros or external references.
- Note/URL: store text as provided. URLs are not fetched in MVP.
- Unsupported files: optionally preserve managed copy with clear metadata-only state; no silent success of extraction.

## OCR

Use local Tesseract, selected supported languages (initial English; evaluate Filipino language pack and accuracy). No generative AI or remote calls. OCR is imperfect; preserve source, indicate when extracted text may be incomplete. Respect cancellation/timeouts/page limits. Evaluate native packaging and language-data licenses.

## Rule-based classification

Rules use weighted keywords, file type, structured regex matches and context. Example receipt clues: "receipt", "total", "invoice"; housing: "rent", "deposit", "apartment". Avoid categorization based solely on one ambiguous word. Select category only above threshold and margin; otherwise Uncategorized. Allow multiple suggested tags; category override always wins. Rule IDs/version recorded; reprocessing does not overwrite manual corrections.

## Field extraction

Regex/validated parsers for emails, phone numbers, currencies, explicit dates and known labels. Store raw source evidence; ambiguous dates and currencies are not guessed. Do not surface sensitive extracted values unnecessarily. No inference of health, financial status or identity beyond literal content. Examples from synthetic fixtures only.

## Limits

Set configurable modest defaults after benchmarks: file size, folder count, PDF pages, image pixels, OCR timeout and extracted text bytes; show limits prior to import and expose partial outcome. Protect against compressed bombs and malformed documents.

## Phase 05 implemented limits, packaging strategy, and synthetic corpus results

### Enforced defaults (`ExtractionLimits`)
- **File size:** 50 MB default (user-configurable 1–512 MB)
- **Extracted text cap:** 512 KiB per item (UTF-8 boundary safe; oversized text reports `partial`)
- **DOCX archive bounds:** max 256 entries, max 16 MiB total uncompressed XML, zip-slip traversal rejected (`DOCX_UNSAFE_ARCHIVE_PATH`), no DTD/external entity expansion or macro execution
- **PDF bounds:** max 200 pages for native digital text extraction (`lopdf`); encrypted/password-protected PDFs fail honestly (`PDF_PASSWORD_PROTECTED`) without attempting bypass; scanned pages (< 15 non-whitespace chars) trigger rasterizer + OCR fallback capped at 20 pages
- **Image bounds:** max `12000 × 12000`, max 50 MP, max 128 MiB decoder allocation (`image::Limits`) verified prior to OCR
- **Local OCR bounds:** 20 s timeout per image/page, cooperative cancellation kills subprocess, strict language allowlist (`eng`, `eng+fil`, `fil`), `--oem 1` LSTM mode for `tessdata_fast`

### Local OCR & rasterizer discovery / packaging strategy
1. Bundled Tauri sidecar/resources (`binaries/tesseract-x86_64-pc-windows-msvc.exe`, `binaries/pdftoppm-x86_64-pc-windows-msvc.exe`, `resources/tessdata/{eng,fil}.traineddata`) — packaged in Phase 10 with Apache-2.0 attribution notices.
2. Explicit local environment overrides (`TESSERACT_PATH`, `TESSDATA_PREFIX`, `PDFTOPPM_PATH`).
3. Standard local Windows installation paths (`C:\Program Files\Tesseract-OCR\`) and `PATH`.
4. If absent at runtime, the app degrades honestly (`OCR_ENGINE_UNAVAILABLE` / `OCR_LANGUAGE_MISSING` / `SCANNED_PDF_RASTERIZER_UNAVAILABLE`) with zero network downloads and full filename searchability preserved.

### Synthetic corpus verification (`phase05_extraction_classification.rs`)
- **Classification rules v1:** 6/6 synthetic corpus cases matched expected categories (English receipt → `receipts`, Taglish `"resibo/bayad/sukli"` → `receipts`, housing apartment/rent → `housing`, student subnet/CIDR → `study`, employee resume/CV → `documents`, single ambiguous word `"total"` → `uncategorized`).
- **Literal field extraction v1:** Verified email, phone, explicit currency (`PHP 42,500.00`, `PHP 14,500.00`), explicit ISO/named dates (`2026-12-15`, `2026-11-04`), and literal URLs with byte-offset provenance (`source_range`). Confirmed ambiguous numeric dates (`03/04/2026`) and bare numbers (`8000`) are NOT guessed.
- **Unverified on host machine:** Real Tesseract OCR accuracy on rendered bitmap images requires installing or bundling `tesseract.exe` + `tessdata_fast` (`eng.traineddata`, `fil.traineddata`) on the Windows device (scheduled for Phase 09/10 evaluation).
