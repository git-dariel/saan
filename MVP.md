# Saan — MVP definition

**Tagline:** Find what you've saved. *(Inspired by the Filipino word "Saan", meaning "Where".)*

## Hypothesis

Ordinary users can retrieve saved information faster than manually searching galleries and folders, without having to label each item or move data to a cloud service.

## Initial audience

People who accumulate screenshots, receipts, documents and links. Initial testing with students, employees and household users. Windows desktop is first; mobile capture and background integrations are not required for release.

## Must ship (P0)

- First launch: no account; optional import; clear local storage location and privacy disclosure.
- Capture: import multiple images (PNG/JPEG), PDFs, TXT/Markdown, DOCX, paste a note or URL, import a chosen directory with preview/limits. URL is saved as text; no automatic network fetching.
- Library: managed copies/photos/documents, original name, timestamps, type, extracted text, status, suggested category, manual corrections; detail view with open/copy/export/remove-from-library.
- Extraction: text-native files and PDFs, DOCX text, OCR for images and scanned PDF pages; unavailable/failed extraction must still allow filename search and retry.
- Rule-based categories and tags, including Uncategorized; user overrides persist. No mandatory organization.
- Search: SQLite FTS5, weighted ranking, phrase/keyword matching, safe normalization, bounded typo/synonym expansion, type/category/date filters, snippets, source previews, deterministic ordering.
- Exact duplicate detection via SHA-256; prompt/skip with explanation, no deletion of originals.
- Background jobs with queued/processing/ready/partial/failed states, visible progress, cancel/retry, restart recovery.
- User-owned portable export/restore: original managed copies, notes, URLs, metadata and checksums. Plain export is explicitly labeled unencrypted. No source-file deletion.
- Basic privacy controls: no network/telemetry, app-managed local storage, clear deletion behavior, OS file permissions, no sensitive logs.
- Accessible UI, light/dark/system theme, responsive desktop layout.

## P1 after P0 validation

Near-duplicate detection, saved smart collections, expanded synonyms, stronger search ranking, optional encrypted vault/backup using reviewed cryptography, more formats.

## P2 / excluded

Mobile app/share sheet, browser extension, watched folders, reminders, connections graph, audio transcription, OCR beyond validated languages, cross-device sync, conversational search, cloud services, accounts, general AI/LLM, embeddings. Any optional network or ML feature requires explicit product approval (existing OCR exception).

## Release gates

Functional acceptance tests pass; originals unchanged; offline flows work; crash/restart recovery tested; export/restore integrity verified; usability test completed; performance measured on documented hardware; known limitations clearly disclosed; installer/packaging validated on Windows.
