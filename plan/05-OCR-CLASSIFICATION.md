# Phase 05 — Extraction, OCR and classification

Prerequisite: 04 passed. Read EXTRACTION_AND_CLASSIFICATION.

- [x] 05.01 Implement extractor adapter and safe format detection; TXT/MD/note/link support.
- [x] 05.02 Add digital PDF and DOCX extraction with strict resource limits.
- [x] 05.03 Integrate local OCR for PNG/JPEG, scanned PDF fallback, language-data discovery and packaging strategy.
- [x] 05.04 Implement versioned category/tag rules and validated literal field extraction with provenance.
- [x] 05.05 Save extracted content/status atomically; protect user corrections; reprocess/retry with limits.
- [x] 05.06 Test malformed/encrypted/oversized files, OCR failures, mixed language and cancellation.
- [x] 05.07 Record accuracy/limits using synthetic corpus; no external model or LLM calls.

Gate: supported formats searchable by extracted content after next phase; failure stays visible and filename preserved. Stop.
