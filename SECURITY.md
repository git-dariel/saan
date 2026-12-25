# Security Policy

## Supported Versions

| Version | Supported |
|---|---|
| `0.1.x` | Yes (current MVP release) |

## Reporting a Vulnerability

Please **do not** include personal files, secrets, real receipts/documents, or live exploit payloads in public GitHub issues.

To report a security vulnerability privately, use **GitHub Private Vulnerability Reporting** under the repository's **Security → Advisories** tab, or contact the maintainer (`@git-dariel`) directly with:
- Affected version and Windows OS version
- Minimal synthetic reproduction steps
- Expected vs. observed behavior

## Security Scope & Honest Boundaries

Saan is a local-first Windows desktop application with zero cloud backend, zero accounts, and zero telemetry. Full threat-model controls, verified protections, and explicit MVP limitations (including unencrypted local storage and unencrypted portable ZIP exports) are documented in:

- [`docs/SECURITY_PRIVACY.md`](docs/SECURITY_PRIVACY.md)
- [`docs/PRIVACY_AND_LIMITATIONS.md`](docs/PRIVACY_AND_LIMITATIONS.md)
