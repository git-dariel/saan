# Testing and quality

## Layers

- Rust unit: normalization, query parsing, ranking, extraction rules, safe paths, hash, category override, archive manifest validation.
- Rust integration: fresh/upgrade SQLite migrations, FTS sync/rebuild, import/cancel/retry/restart, duplicate handling, export/restore and disk/permission failures.
- UI: component states, search debounce, keyboard/focus, import errors, filters, empty states, delete/export confirmation.
- Desktop E2E: select synthetic files, capture, search, preview, export/restore, offline launch. Verify actual Tauri tooling supports target OS during setup; manual checklist if automated desktop runner unavailable.
- Security: malicious paths, symlink/junction boundaries, parser limits, SQL/FTS injection, untrusted text/XSS, log redaction, archive bombs, tampering.
- Usability: 5–8 participants, no coaching, target tasks in PRODUCT_REQUIREMENTS. Use consent and anonymized observations.

## Fixtures

Generate synthetic PNG/JPEG text, digital/scanned PDFs, DOCX, TXT, Markdown, notes, URLs, duplicates, corrupted files, Unicode/mixed-language snippets, amounts and dates. Do not use private real screenshots or documents. Include known expected query results and extraction limitations.

## Verification commands

During bootstrap establish actual package scripts and Rust commands; document them in README. Candidate gates: frontend format/lint/typecheck/test/build, cargo fmt --check, cargo clippy, cargo test, target installer build. Do not mark any command executed before implementation. Every phase records exact commands and observed result.

## Release checklist

Functional, offline, privacy, accessibility, restore, performance, Windows installation/uninstallation and no loss of library without consent. Record skipped tests with reason and impact.
