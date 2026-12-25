# Deterministic smart search

## Goal

Retrieve remembered information from filenames, saved content and metadata. No LLM, embedding, model API or opaque generated answer.

## Pipeline

1. Preserve original text; normalize separate index text with Unicode normalization/case folding. Preserve important numbers, accents where useful, and punctuation in paths/URLs.
2. Tokenize query. Limit query length/tokens. Recognize explicit quoted phrases, type/category/date filters and bounded numeric filters; plain text remains accepted.
3. Construct safe FTS5 expressions from escaped tokens, never interpolate raw user query syntax or SQL.
4. Generate candidates using FTS5/BM25 with title/tag weighting, phrase matches, exact filenames and structured filters. Expand only small approved English/Filipino/Taglish synonym sets (e.g., resibo/receipt), bounded fuzzy matching for short candidate vocabulary; avoid combinatorial expansion.
5. Rerank a bounded candidate set using documented normalized factors: lexical relevance, phrase/title match, typo penalty, optional mild recency. FTS5 bm25 sorts lower-is-better before score normalization; don't simply add it to unrelated positive scores.
6. Stable deterministic tie-break using item ID; results show matched snippets and original source. Escape highlights as plain text.
7. Empty query shows recent items; no match explains limitations and suggests simpler terms. No false claim of semantic understanding.

## Numeric/date behavior

Parse explicit amounts like "below 8000" only if reliably tied to a supported extracted amount or user filter. Unknown numeric metadata must not be silently treated as zero. "Cheap" has no fixed meaning; suggest amount filter. Ambiguous dates remain textual. Show active filters and let users remove them. Start with basic type/category/import-date filters; richer numeric fields can be enabled only with tested extraction.

## Evaluation

Synthetic corpus with typo, mixed-language, filename, OCR errors, exact phrase, ambiguous number, duplicates, empty and injection-like cases. Proposed target: at least 90% of supported fixture queries find intended item in top 5; p95 under 300 ms for 10k metadata/text records on documented reference hardware after warmup. Measure cold start separately; targets not promises. Record precision, recall proxy, failed queries, latency. Optimize from evidence; no Tantivy until benchmark shows need.

## Explainability

Show phrases such as “matched title”, “matched document text” or “matched category”. No invented field values. User can see original source and correct metadata.

## Phase 06 measured benchmark, limitations, and Tantivy decision

### 10,000-record synthetic benchmark (`phase06_smart_search.rs`)
- **Environment:** Windows 11 Pro (`10.0.26300` x64), Rust `1.101.0` (`test`/debug unoptimized profile), bundled SQLite (`rusqlite 0.44`, WAL mode, FTS5 `unicode61`).
- **Corpus:** 10,000 synthetic metadata + text records indexed into `items` and `items_fts`.
- **Methodology:** 1 cold query immediately after seeding + 50 warm queries (10 varied queries × 5 rounds, including multi-word, quoted phrase, Taglish synonym, numeric token, and no-match fallback queries).
- **Observed latency:**
  - Cold query: **21.60 ms**
  - Warm p50: **25.23 ms**
  - Warm p95: **41.99 ms** (target: < 300 ms)
  - Warm max: **43.02 ms**
- **Relevance corpus:** **10/10 (100%)** supported synthetic queries returned the intended item in the top 5 (exact phrase, subnet study notes, resume, Mandaluyong housing, Taglish `resibo` and `upa`, `cv` synonym, two-word typo `netwroking subent`, Unicode diacritic folding `cafe nino` → `Café Niño`, and failed encrypted PDF filename match).

### Documented query limitations (honest non-generative boundaries)
- **Typo fallback scan bound:** Fuzzy Levenshtein fallback scans at most the 500 most recent filtered records when exact/synonym FTS5 yields fewer than 5 hits. On corpora > 500 items, an older item with a severe typo in every query token may not be recovered unless at least one token matches via FTS5.
- **Subjective / semantic queries:** Queries like `"cheap apartment"` or open-ended paraphrases with zero shared lexical/synonym tokens are not understood semantically; `"cheap"` / `"mura"` surfaces explicit amount-filter guidance rather than guessing a threshold.
- **Ambiguous numeric/date expressions:** Bare numbers without currency units and ambiguous numeric dates (`03/04/2026`) are not indexed as structured amounts/dates; `"below 15000"` matches only items with literal extracted `currency_amount` metadata and never treats unknown amounts as zero.

### Tantivy re-evaluation (ADR-004 decision)
- **Decision: Keep SQLite FTS5; do NOT adopt Tantivy for MVP.**
- **Evidence:** Warm p95 is **41.99 ms** (and cold is **21.60 ms**) on 10,000 records even in an unoptimized debug build — >7× faster than the 300 ms budget — with transactional single-DB consistency, zero duplicate on-disk index, and zero extra crate/packaging burden. Revisit only if real-world corpora exceed 50k+ full-text documents and measured warm p95 approaches 300 ms.
