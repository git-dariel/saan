# Phase 01 — Setup and dependencies

Prerequisite: explicit authorization. Read TECH_STACK, ARCHITECTURE, ADRs, AGENTS.

- [x] 01.01 Inspect repository, confirm target OS/version and tools; record installed versions.
- [x] 01.02 Verify official Tauri v2 Windows prerequisites (Rust, build tools, WebView2), Node/package manager and supported Vite/React/Tailwind/shadcn combinations.
- [x] 01.03 Evaluate SQLite FTS5, Tesseract binaries/language packaging, PDF/DOCX extraction and dependencies/licenses; record decisions and rejected alternatives.
- [x] 01.04 After approval, initialize minimal Tauri/React/TS/Vite skeleton; lock dependencies and establish formatting/lint/test scripts.
- [x] 01.05 Configure narrow default Tauri permissions/CSP, no network requirement, ignore local DB/files/secrets/build outputs.
- [x] 01.06 Smoke test dev launch and minimal build; record exact commands/results and prerequisites.

Gate: dependency sources/versions documented, starter opens on target device, first checks pass or blockers recorded, no feature code. Stop.
