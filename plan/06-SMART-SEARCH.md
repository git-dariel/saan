# Phase 06 — Smart search without AI

Prerequisite: 05 passed. Read SEARCH_ENGINE, PERFORMANCE.

- [x] 06.01 Create synthetic search corpus and expected result relevance tests before implementation.
- [x] 06.02 Implement normalization/tokenization, safe FTS5 query builder, incremental index and rebuild.
- [x] 06.03 Implement structured filters, BM25 field weighting, exact title/phrase matching and stable tie-break.
- [x] 06.04 Add bounded fuzzy and curated English/Filipino/Taglish synonyms with regression tests.
- [x] 06.05 Produce safe snippets and match reasons; no invented data. Handle empty/no results.
- [x] 06.06 Add paginated typed command, debounce/cancellation and stale-result handling in UI.
- [x] 06.07 Benchmark 10k records, test query injection/Unicode/typos and document failed queries.
- [x] 06.08 Re-evaluate whether Tantivy or further indexing is needed based on measurements.

Gate: deterministic supported-query test suite and top-five target reviewed; latency measured and known limitations documented. Stop.
