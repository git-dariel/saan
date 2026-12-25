# ADR-002/003/004: Initial implementation proposals

Status: Proposed, confirm at Phase 01.

- Managed copies retain portability and avoid broken references; cost is extra disk space. Show storage impact and preserve originals.
- Windows first reduces test/packaging burden; macOS/Linux and mobile are future scope.
- SQLite FTS5 minimizes infrastructure; Tantivy remains optional if measured relevance or scale warrants it.
- No encryption-vault promise in P0; OS permissions and plaintext export warnings are explicit. Design audited encryption/keys separately.
