# Phase 10 — Windows packaging and release readiness

Prerequisite: 09 passed, explicit release-readiness authorization. Publishing is separate.

- [x] 10.01 Validate installer configuration, WebView2 requirements, OCR/language assets and dependency notices.
- [ ] 10.02 Build installer on target platform; clean-device install, offline launch and sample capture/search/export. *(Installer built & verified on Windows 11 Pro x64 dev host; fresh clean separate Windows 10/11 VM without dev tools remains a manual pre-distribution check.)*
- [x] 10.03 Test update/uninstall policy, preserved library and backup warnings; no destructive default.
- [x] 10.04 Write user guide, limitations, privacy statement, troubleshooting and release notes from actual behavior.
- [x] 10.05 Verify artifacts, checksums, known issues; assess signing requirements/cost and do not misrepresent unsigned installer.
- [x] 10.06 Obtain approval before tagging, pushing, publishing or distributing anything. *(Explicitly authorized by user; pushed `main` and tag `v0.1.0` to `https://github.com/git-dariel/saan` and published GitHub Release `v0.1.0` with `Saan_0.1.0_x64-setup.exe` and `SHA256SUMS.txt`.)*

Gate: verified local release artifact and documented readiness, no automatic public release.
