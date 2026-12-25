# Saan — Product requirements

## Problem and jobs to be done

Information is easy to capture but difficult to retrieve. Screenshots, receipts, PDFs, links and notes live in separate applications. Manual naming and organization is a recurring burden. Users need a single place to find the information they already have.

- When I save something quickly, preserve it without asking me to organize it.
- When I remember a few words, find the original item and show why it matched.
- When I change devices, let me take my information with me.
- When processing fails, explain what is still searchable and how to retry.

## Personas and sample journeys

| Persona | Need | Example |
|---|---|---|
| Student | Find old study material | Search "networking subnet" |
| Employee | Retrieve saved paperwork | Search "resume" and filter documents |
| Household user | Find receipt and warranty | Search "laptop warranty" |
| Rental seeker | Compare saved listings | Search "apartment Mandaluyong" |

## Requirements and traceability

| ID | Requirement | Acceptance |
|---|---|---|
| PR-01 | First launch without account | Offline user can reach Home and import |
| PR-02 | Capture with permission | Only selected paths read; source unchanged |
| PR-03 | Automatic processing | Every item has honest status and searchable metadata |
| PR-04 | Fast retrieval | Relevant fixture appears in top 5 for supported queries |
| PR-05 | Automatic organization | Rule suggestions appear; manual edits persist |
| PR-06 | Usable library | Open, copy, filter, rename display title, export, remove |
| PR-07 | Portability | Round-trip export/restore preserves originals and metadata |
| PR-08 | Privacy | Zero required runtime network; no sensitive logs |
| PR-09 | Accessibility | Keyboard-first flows, labels, focus and contrast verified |
| PR-10 | Resilience | Interrupted processing resumes/retries without data corruption |

## Validation before expanding

Use 5–8 consenting participants and synthetic or participant-owned non-sensitive examples. Give tasks without coaching: save 3 items, find a previously saved item, correct category, export, and understand a failed import. Compare retrieval time to their usual workflow. Provisional targets: at least 80% task success without help, median retrieval faster than baseline, no loss of originals. These are proposed targets, not observed results.
