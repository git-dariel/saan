# Performance and reliability

Prioritize perceived responsiveness, bounded resource use and predictable offline operation. Benchmarks are proposed until measured.

- Background queue with bounded CPU/IO concurrency (start low, tune on hardware); blocking extraction off UI/async executor threads.
- Import metadata visible early, process incrementally, debounce search (roughly 150–250 ms), cancel stale searches and cap results.
- Lazy thumbnails/previews, virtualization/pagination for large libraries, no full decode on main thread.
- Stream hashing and copying, limit file/page/image/archive sizes, avoid loading entire corpus into memory.
- Index incrementally, use SQLite transactions and appropriate indexes; benchmark query plans. FTS rebuild via explicit maintenance.
- Jobs durable, cancellation cooperative, startup recovery reconciles staged/orphaned files. Backpressure rather than loading unlimited jobs.
- Hardware awareness uses measured OS logical cores and available memory via approved local API; no profiling uploads. Allow user to override low/balanced concurrency settings. Do not claim fixed RAM profiles guarantee speed.

## Initial targets (not measured)

- 10k-item corpus, p95 search latency under 300 ms warm, cold reported separately.
- Scroll and typing remain responsive during import; no sustained main-thread blocking attributable to extraction.
- Import progress visible within 1 second of accepted job on reference device.
- Idle app does not spin queue; measure CPU/RAM/disk on reference Windows device.
- Test on 4 GB and 8/16 GB devices if available; document limits rather than fabricate measurements.

Benchmark corpus, device/OS, versions, concurrency, cold/warm methodology, OCR throughput, p50/p95, errors and memory high-water mark. Record before/after when optimizing.

## Phase 09 measured benchmarks (2026-12-26)

### Reference hardware & toolchain
- **CPU:** 12th Gen Intel(R) Core(TM) i5-12400 (6 physical / 12 logical cores)
- **RAM:** 7.78 GB total (~8 GB class; 3.36 GB free at test start)
- **OS:** Microsoft Windows 11 Pro `10.0.26300` Build `26300` (64-bit)
- **Versions:** Rust `1.101.0` (`--release` optimized build), bundled SQLite (`rusqlite 0.44`, WAL mode, FTS5 `unicode61`), Tauri `2.13.1`, WebView2 `159.0.4402.78`, Node `v20.19.4`.

### Measured results (`cargo test --release --test phase09_benchmarks -- --nocapture` + release binary check)

| Benchmark | Methodology / Corpus | Observed Result | Target / Status |
|---|---|---|---|
| **10k Search (cold)** | 10,000 synthetic records in file-backed SQLite WAL + FTS5 (`library.db` = 7.03 MB; seed time = 270.17 ms); 1st query | **15.37 ms** | Reported separately (`EXPLAIN QUERY PLAN` uses `items_fts`) |
| **10k Search (warm)** | 100 varied queries (10 patterns × 10 rounds: phrase, Taglish synonym, multi-word, no-match) | **p50: 12.14 ms · p95: 15.10 ms · p99: 21.33 ms · max: 22.07 ms** | **PASS** (< 300 ms target; ~20× margin) |
| **Bulk import commit** | 45 synthetic files (15 TXT + 15 DOCX + 15 PNG): scan + managed copy + SHA-256 + immediate DB/FTS visibility | **scan: 7.17 ms · commit: 125.28 ms** | **PASS** (< 1000 ms visibility target) |
| **Concurrency tuning (before → after)** | 45 synthetic files processed by `ExtractionPipelineProcessor` (stub OCR, real TXT/DOCX/PNG decode) | **Low (1 worker): 90.75 ms → Auto (3 workers on 12 cores): 70.93 ms** | **21.8% faster** with bounded `Auto` concurrency |
| **Image preview cache** | EXIF-stripped PNG thumbnail generation (`160×120`) cold vs cached | **cold: 18.25–20.69 ms → warm cache: 7.19–8.50 ms** | **~2.5× faster** on cached load |
| **Portable ZIP v1 backup** | Export + restore 45 managed files (`19.4 KB` ZIP) with SHA-256 verification + FTS5 rebuild | **export: 18.42–18.53 ms · restore: 104.16–109.57 ms** | Fast, zero data loss |
| **Release binary & idle footprint** | `personal-info-organizer.exe` (later renamed `saan.exe`; 17.33 MB) observed idle for 5 s after launch | **WorkingSet: 41.17 MB · PrivateMem: 5.65 MB · CPU delta (5 s): 0 ms** | **PASS** (zero idle queue spin; WebView2 child renderer processes measured separately by OS) |

### Unverified / pending hardware measurements
- **Real Tesseract OCR throughput:** Not measured on this host because `tesseract.exe` + `tessdata_fast` are not yet installed/bundled (will be measured once packaged in Phase 10).
- **4 GB RAM device:** Not available in this environment; `Low (1 worker)` concurrency profile is exposed in Settings for constrained machines.
- **Usability pilot (5–8 human participants):** Protocol prepared in [USABILITY_PILOT.md](USABILITY_PILOT.md); not yet conducted.
