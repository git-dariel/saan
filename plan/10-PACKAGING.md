# Phase 10 — Windows packaging and release readiness

Prerequisite: 09 passed, explicit release-readiness authorization. Publishing is separate.

- [x] 10.01 Validate installer configuration, WebView2 requirements, OCR/language assets and dependency notices.
- [ ] 10.02 Build installer on target platform; clean-device install, offline launch and sample capture/search/export. *(Installer built & verified on Windows 11 Pro x64 dev host; fresh clean separate Windows 10/11 VM without dev tools remains a manual pre-distribution check.)*
- [x] 10.03 Test update/uninstall policy, preserved library and backup warnings; no destructive default.
- [x] 10.04 Write user guide, limitations, privacy statement, troubleshooting and release notes from actual behavior.
- [x] 10.05 Verify artifacts, checksums, known issues; assess signing requirements/cost and do not misrepresent unsigned installer.
- [ ] 10.06 Obtain approval before tagging, pushing, publishing or distributing anything. *(No git tag, push, or public distribution performed; awaiting explicit user approval.)*

Gate: verified local release artifact and documented readiness, no automatic public release.
