# AGENTS.md — Repository instructions

These instructions apply across this repository. A more specific nested AGENTS.md may refine local conventions without overriding product/security constraints.

## Mission and authorization

- Build only the explicitly authorized task or phase. This repository begins with documentation only. Do not initialize, install dependencies, generate code, start a server, build, commit, push, or deploy until the human explicitly authorizes implementation.
- Before implementation read README.md, MVP.md, relevant docs, plan/README.md, plan/STATUS.md, and the selected phase.
- State the intended changes and constraints; inspect existing files and respect human edits. Do not silently change scope or architecture.
- Complete tasks in dependency order. Stop at each phase gate, record evidence, unresolved risks and next recommended task. Ask before advancing.
- Never mark a task complete without verifying its acceptance criteria. If a test cannot run, record it as unverified.

## Non-negotiable product rules

1. Local-first; no account, cloud backend, telemetry, external AI service, LLM, embeddings, or paid API in MVP.
2. Local OCR (including ML-based recognition) is allowed. Search/classification are deterministic, non-generative algorithms. No arbitrary model downloads.
3. User-owned data, explicit import consent, no full-device scan, no silent external transfers.
4. Never modify/delete source files. Duplicates are suggested, never silently removed.
5. UI must remain responsive during import, OCR, and indexing. Display honest progress/errors and allow cancel/retry.
6. Search results reference actual source items. Never fabricate extracted fields.
7. Secrets and private file contents must never enter logs, fixtures, analytics, source control, or third-party services.
8. Optional features beyond MVP require approval; document changes to constraints in ADRs.

## Engineering rules

- Tauri v2, React, TypeScript strict mode, Vite, Tailwind, shadcn/ui, Rust, SQLite with FTS5, Tesseract OCR, Tokio for async coordination; benchmark before adopting Tantivy or other heavier engines.
- Keep UI, domain/application logic, storage, extraction adapters, and Tauri command boundary separate. Use typed inputs/results/errors. Renderer must not perform direct unrestricted filesystem or SQL access.
- Use narrow Tauri capabilities, validate all paths and command inputs; treat imported files, OCR, and rendered text as untrusted.
- Use parameterized SQL and numbered, transactional migrations. Persist versioned, reproducible configuration.
- Bound concurrency, file sizes, archive expansion, OCR resources, and search queries. Run blocking work off async/UI threads.
- Prefer incremental indexing and simple designs. Do not introduce microservices, Docker, Kubernetes, network servers or an admin panel.
- Use accessible components with keyboard navigation, focus states, readable labels, and explicit empty/loading/failure states.
- Add tests for success, failure, cancellation, restart, file safety and regressions. Use synthetic, nonpersonal fixtures only.
- Verify official dependency docs, supported versions, licensing, OS packaging and FTS5 availability during setup. Avoid inventing exact APIs.
- Keep formatting/lint/type-check/test/build instructions current once tools are initialized. Never claim success without actual output.
- Do not add dependencies or architecture layers solely for future possibilities.
- Do not commit/push or configure external accounts without approval.

## End-of-task report

Record task IDs, files changed, verification commands/results, known limitations, manual checks, and next phase. Update plan/STATUS.md; leave unchecked items that are not verified. If a requirement changes, update docs and add an ADR before implementation.
