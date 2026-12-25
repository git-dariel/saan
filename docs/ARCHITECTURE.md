# Architecture

## Runtime

Desktop Tauri app. React/Vite WebView UI calls narrowly scoped Rust Tauri commands/events; no HTTP server or cloud backend.

UI -> typed command boundary -> application services -> domain policies -> storage/extraction adapters.

Rust coordinates import, extraction, indexing, search, jobs, export/restore. SQLite is canonical metadata; managed original copies live in a local library directory. Thumbnails/extracted text are derived and rebuildable. FTS5 supports local keyword search.

## Proposed repository layout (future; do not scaffold yet)

- src/app, features/{home,library,capture,search,settings}, components, lib/types
- src-tauri/src/{commands,application,domain,infrastructure,jobs}
- src-tauri/migrations
- tests/fixtures, tests/e2e
- docs, plan

## Boundaries

UI does not access unrestricted filesystem or database directly. Domain business rules do not depend on Tauri. Extractors use an adapter interface with type, limits, output text/status, structured warnings. Queue owns concurrency/cancellation. Search receives typed query and filter data, not raw SQL.

## Consistency

Stage managed copy in temp directory on same volume, hash and validate, atomically rename to owned path, persist item/job in transaction; reconcile orphan temp/managed files on startup. Cross-file/DB operations cannot be a single atomic transaction; implement recovery explicitly. Use stable UUIDs rather than user filenames for storage paths. Originals remain untouched. Durable state before UI success. Use transactionally updated FTS entries when extracted text changes. Rebuild index from canonical DB.

## Platform

Windows first: verify WebView2, Rust toolchain, C++ build prerequisites and native OCR packaging from official documentation. Plan macOS/Linux later with platform-specific permissions, installer, filesystem and OCR tests. No WSL requirement for ordinary users. No Docker or background service for MVP.

## Alternatives

Start SQLite FTS5; Tantivy only with benchmark evidence. No LLM, embedding service, vector DB, or cloud queue. Avoid parallel architectures until usage data warrants them.
