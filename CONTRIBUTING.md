# Contributing to Saan

Thank you for your interest in contributing to **Saan** (`saan.`). Please review these guidelines before opening an issue or submitting a pull request.

## Non-Negotiable Product & Privacy Rules

All contributions must preserve Saan's core principles (see [`AGENTS.md`](AGENTS.md) and [`docs/SECURITY_PRIVACY.md`](docs/SECURITY_PRIVACY.md)):

1. **Local-first & offline:** No accounts, cloud backends, telemetry, external CDN assets/fonts, LLMs, embeddings, or paid APIs.
2. **Never modify or delete user originals:** Imports always create managed copies inside the app's private directory. Duplicates are flagged or skipped, never silently removed.
3. **Explicit user consent:** Never scan the device automatically, fetch saved URLs in the background, or download external tools without an explicit user action.
4. **Honest deterministic results:** Never fabricate extracted fields, ETAs, or AI answers. Keep error states visible and retryable.
5. **No personal data in commits or tests:** Use synthetic, non-personal test fixtures only (`*.invalid` emails/domains, synthetic images/PDFs/DOCX files). Never commit `.db` files, real receipts, screenshots, or secrets.

## Local Development Setup

### Prerequisites (Windows 10 / 11 x64)

- Visual Studio 2022 (**Desktop development with C++** + Windows SDK)
- Microsoft Edge WebView2 Runtime
- Rust stable (`rustup`, `rustfmt`, `clippy`)
- Node.js 20+ and `pnpm`

### Install & Run

```powershell
pnpm install
pnpm tauri:dev
```

## Required Checks Before Opening a Pull Request

Every PR should pass all frontend and Rust quality gates cleanly with zero warnings:

```powershell
# Frontend checks
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build

# Rust checks (from src-tauri/)
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Pull Request Guidelines

- Keep UI, domain/application logic, storage, extraction adapters, and the Tauri command boundary cleanly separated.
- Keep Tauri capabilities minimal (`src-tauri/capabilities/default.json`) and CSP restrictive (`src-tauri/tauri.conf.json`).
- Add regression tests for bug fixes, security edge cases, cancellation, and restart recovery.
- If a change alters user-facing behavior or constraints, update the relevant documentation in `docs/` and record architectural changes in `docs/adr/`.

## Reporting Bugs or Suggesting Features

Open a GitHub Issue with:
- Windows version and Saan version (e.g., `v0.1.0`)
- Steps to reproduce (using non-personal sample files)
- Expected vs. actual behavior
