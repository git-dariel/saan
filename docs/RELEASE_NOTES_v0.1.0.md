# Saan v0.1.0 — Local Release Notes & Readiness Report

**Product:** Saan (`saan.`) — *Find what you've saved.*  
**Version:** `0.1.0` (MVP local release candidate; **NOT** publicly published or distributed)  
**Target Platform:** Windows 10 / 11 (x64)  
**Build Date:** 2026-12-26  
**Code Signing Status:** **UNSIGNED (`Authenticode: NotSigned`)** — do not distribute publicly as signed software.

---

## Release Artifacts & SHA-256 Checksums

| Artifact | Path | Size | SHA-256 | Authenticode |
|---|---|---|---|---|
| **Windows NSIS Installer** | `src-tauri/target/release/bundle/nsis/Saan_0.1.0_x64-setup.exe` | 5,100,393 bytes (4.86 MiB) | `75EA120F64399ED85A86FC5279E13793E66ED40BFCF71F4E43EC3170AEDC6F13` | `NotSigned` |
| **Release Executable** | `src-tauri/target/release/saan.exe` | 18,552,320 bytes (17.69 MiB) | `2FC454781BCC0117FC35C1C9F861E2EB8107BE558D8510CE109D352991F47537` | `NotSigned` |

Verify on Windows PowerShell:
```powershell
Get-FileHash .\Saan_0.1.0_x64-setup.exe -Algorithm SHA256
```
(Also stored in [SHA256SUMS.txt](SHA256SUMS.txt).)

---

## Highlights Included in `v0.1.0`

- **Local-first & private:** Zero accounts, zero cloud backend, zero telemetry, zero remote AI/LLM calls, restrictive CSP, narrow Tauri `core:default` capability, and bundled offline Inter Variable font.
- **Non-destructive capture & background processing:** Multi-file and folder import preview (symlinks, unsupported types, oversized files, and SHA-256 exact duplicates flagged before copying), offline Note & Link capture, bounded Tokio background worker with cancel/retry/restart recovery, and persistent cross-page progress bar.
- **Extraction, local OCR & deterministic rules:** TXT/MD, bounded DOCX (`zip` + `quick-xml`), digital PDF (`lopdf` with encrypted-PDF detection), local Tesseract OCR (`v5.4.0` silent execution + onboarding/Settings one-click `winget` installer + one-click batch reprocessing), deterministic rule categories/tags, and literal field provenance. User title/category/tag edits are preserved across reprocessing.
- **Fast deterministic search (`Ctrl+K`):** SQLite FTS5 + BM25 weighting, phrase queries, typo tolerance, Unicode diacritic folding, curated English/Filipino synonyms, numeric amount filters, snippets, and match-reason badges.
- **Library, Details & Portable Backup v1:** Exact SQLite `GROUP BY category_id` totals, paginated Library, EXIF-stripped PNG previews, OS-confirmed open, single-item export, and Portable Format v1 ZIP export/restore with streaming SHA-256 verification and isolated restore directory.
- **Windows XP UI (Luna Blue Light & Royale Noir Dark):** Fixed Explorer Task Pane sidebar, authentic XP controls/dialogs/tabs/progress bars, and verified WCAG AA (≥ 4.5:1) contrast across both themes.
- **Safe per-user Windows installer:** Installs to `%LOCALAPPDATA%\Saan` with bundled `THIRD_PARTY_NOTICES.md`; upgrading or uninstalling preserves `%LOCALAPPDATA%\com.local.personalinfoorganizer\library` untouched.

---

## Automated Verification Evidence

- **Frontend:** `pnpm format:check`, `pnpm lint` (0 warnings), `pnpm typecheck`, `pnpm test` (**9/9 Vitest tests** including WCAG AA contrast, onboarding Tesseract installer, cross-page OCR persistence, and full-library category totals), `pnpm build` (zero external CDNs, zero synthetic demo fixtures).
- **Backend (Rust):** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings), `cargo test` (**26/26 Rust tests** across Phases 01–09 + batch reprocessing).
- **Release Benchmarks (Windows 11 Pro x64, i5-12400, 7.78 GB RAM):** 10k FTS5 cold 15.37 ms / warm p95 15.10 ms (< 300 ms budget); 45-file commit 125.28 ms; 0 ms idle CPU over 5 s.
- **Installer Host Smoke Test (Windows 11 Pro x64):** Silent install (`Saan_0.1.0_x64-setup.exe /S`) exit 0 → verified `saan.exe`, `THIRD_PARTY_NOTICES.md`, `uninstall.exe` → launched installed `saan.exe` (`MainWindowTitle='Saan'`, clean close) → silent uninstall (`uninstall.exe /S`) exit 0 → verified 884 files in `%LOCALAPPDATA%\com.local.personalinfoorganizer\library` remained 100% preserved.

---

## Known Issues & Unverified Pre-Distribution Gates

1. **Unsigned Installer (`Authenticode: NotSigned`):** Windows Defender SmartScreen will likely display *"Windows protected your PC"* on other machines until signed with a trusted certificate.
2. **Clean Separate Device Verification (`10.02`):** Installer was verified on the development Windows 11 Pro host; a fresh clean Windows 10/11 VM without Rust/Node/WebView2 dev tools has not yet been tested.
3. **Human Usability Pilot (`09.05`):** Protocol is ready in [USABILITY_PILOT.md](USABILITY_PILOT.md), but sessions with 5–8 consenting human participants have not yet been run.
4. **4 GB RAM Benchmark & Real Bitmap OCR Throughput:** Not measured on a 4 GB host; `Low (1 worker)` concurrency profile is exposed in Settings. Real-world Tesseract OCR speed varies by image resolution and CPU.
5. **Scanned Image-Only PDFs:** Require local `pdftoppm` (`PDFTOPPM_PATH` or `PATH`); digital PDFs work natively without it.
6. **Unencrypted MVP Storage & Backups:** See [PRIVACY_AND_LIMITATIONS.md](PRIVACY_AND_LIMITATIONS.md).

---

## Windows Code-Signing Assessment (Before Any Public Distribution)

Signing is **not required** for personal local use on your own machine, but **strongly recommended** before distributing `Saan_0.1.0_x64-setup.exe` to external users:

| Option | Approximate Cost | SmartScreen Reputation | Notes |
|---|---|---|---|
| **Unsigned (current `v0.1.0`)** | \$0 | Triggers SmartScreen warning on new PCs | Acceptable for personal/local testing only; always disclose honestly and publish SHA-256 checksums. |
| **Microsoft Azure Trusted Signing** | ~\$9.99/month (Basic tier) | Strong immediate SmartScreen trust | Cloud HSM signing (no physical USB token), integrates with Tauri `signCommand` / `signtool`; requires identity/organization validation (availability varies by country/entity type). |
| **Standard OV Authenticode (Sectigo / SSL.com / DigiCert)** | ~\$200–\$450/year (+ hardware/cloud HSM) | Builds reputation over downloads (initial SmartScreen warnings common) | CA/B Forum rules require FIPS 140-2 Level 2 hardware token or cloud HSM. |
| **EV Authenticode Certificate** | ~\$350–\$700/year (+ HSM) | Faster SmartScreen reputation establishment | Requires registered business entity verification. |

**Recommendation:** Keep `v0.1.0` explicitly labeled **unsigned** for internal/pilot testing; if preparing a public Windows release later, evaluate **Azure Trusted Signing** first for lowest ongoing cost and cleanest CI/Tauri integration.
