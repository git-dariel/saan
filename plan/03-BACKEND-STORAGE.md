# Phase 03 — Rust core, database and storage

Prerequisite: 02 passed. Read DATA_MODEL, STORAGE_BACKUP, SECURITY_PRIVACY.

- [x] 03.01 Establish domain types, typed errors, application services and command adapter.
- [x] 03.02 Initialize SQLite schema, migrations, FTS5 availability and foreign keys; tests for fresh/migrated DB.
- [x] 03.03 Implement app-owned paths, managed file staging, streaming hash, limits and recovery.
- [x] 03.04 Implement item/category/tag/settings repositories and safe CRUD; protect user overrides.
- [x] 03.05 Add narrow command capabilities, validate payloads, diagnostic redaction.
- [x] 03.06 Verify source files unchanged, invalid path and failure cases; demonstrate database restart.

Gate: persisted records survive restart, no unrestricted filesystem access, migrations and security tests pass. Stop.
