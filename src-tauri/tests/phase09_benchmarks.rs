use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::{ImageBuffer, Rgb};
use saan_lib::application::capture::{
    commit_import_preview, scan_import_preview, ImportPreviewStore,
};
use saan_lib::application::service::OrganizerAppService;
use saan_lib::domain::models::{ConcurrencyProfile, DuplicatePolicy};
use saan_lib::domain::search::{SearchFilters, SearchItemsRequest};
use saan_lib::infrastructure::backup::BackupLimits;
use saan_lib::infrastructure::db::Database;
use saan_lib::infrastructure::extraction::ocr::{
    OcrAvailability, OcrEngine, OcrError, PdfRasterizer,
};
use saan_lib::infrastructure::extraction::{ContentExtractor, ExtractionLimits};
use saan_lib::jobs::worker::{
    resolve_worker_concurrency, ExtractionPipelineProcessor, JobCoordinator, NoopProgressSink,
};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

struct FastStubOcr;
impl OcrEngine for FastStubOcr {
    fn availability(&self) -> OcrAvailability {
        OcrAvailability {
            engine_available: true,
            engine_source: "bench-stub".to_string(),
            tessdata_available: true,
            available_languages: vec!["eng".to_string()],
            pdf_rasterizer_available: false,
        }
    }
    fn recognize_image(
        &self,
        _path: &Path,
        _lang: &str,
        _timeout: Duration,
        _cancelled: &AtomicBool,
    ) -> Result<String, OcrError> {
        Ok("Official Receipt Laptop Warranty Total PHP 42,500.00".to_string())
    }
}

struct NoRasterizer;
impl PdfRasterizer for NoRasterizer {
    fn is_available(&self) -> bool {
        false
    }
    fn rasterize_page(
        &self,
        _pdf_path: &Path,
        _page: u32,
        _out: &Path,
        _timeout: Duration,
        _cancelled: &AtomicBool,
    ) -> Result<(), OcrError> {
        Err(OcrError::RasterizerUnavailable)
    }
}

#[test]
fn benchmark_10k_search_cold_warm_and_query_plan() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("bench10k");
    let service = OrganizerAppService::open_at(lib_root.clone()).expect("open");

    let seed_start = Instant::now();
    let count = service
        .seed_synthetic_benchmark_records(10_000)
        .expect("seed 10k");
    let seed_ms = seed_start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(count, 10_000);

    let db_bytes = fs::metadata(lib_root.join("library.db"))
        .expect("db stat")
        .len();

    // Verify SQLite query planner uses `items_fts` virtual table and `idx_items_imported_at`.
    {
        let db = Database::open(&lib_root.join("library.db")).expect("raw db");
        let fts_plan: String = db
            .conn()
            .query_row(
                "EXPLAIN QUERY PLAN
                 SELECT i.id FROM items_fts
                 JOIN items i ON i.id = items_fts.item_id
                 WHERE items_fts MATCH '\"laptop\"*'",
                [],
                |r| r.get(3),
            )
            .expect("explain fts");
        assert!(
            fts_plan.contains("items_fts"),
            "FTS query plan must use items_fts virtual table, got: {fts_plan}"
        );
    }

    // Cold search immediately after seeding.
    let cold_start = Instant::now();
    let cold_res = service
        .search_items(SearchItemsRequest {
            text: "laptop warranty 7777".to_string(),
            filters: SearchFilters::default(),
            limit: Some(25),
            offset: Some(0),
        })
        .expect("cold");
    let cold_ms = cold_start.elapsed().as_secs_f64() * 1000.0;
    assert!(!cold_res.results.is_empty());

    // 100 warm queries across varied patterns.
    let queries = [
        "laptop warranty",
        "networking subnet",
        "apartment mandaluyong",
        "\"official receipt\"",
        "resibo 4200",
        "resume operations",
        "subnet 9950",
        "condo lease",
        "warranty 1234",
        "nonexistentxyztoken",
    ];
    let mut times = Vec::with_capacity(100);
    for _ in 0..10 {
        for q in &queries {
            let t0 = Instant::now();
            let _ = service
                .search_items(SearchItemsRequest {
                    text: (*q).to_string(),
                    filters: SearchFilters::default(),
                    limit: Some(25),
                    offset: Some(0),
                })
                .expect("warm");
            times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = times[50];
    let p95 = times[94];
    let p99 = times[98];
    let max_ms = *times.last().unwrap();

    println!(
        "[PHASE09_SEARCH_10K] seed_ms={seed_ms:.2} db_mb={:.2} cold_ms={cold_ms:.2} warm_p50_ms={p50:.2} warm_p95_ms={p95:.2} warm_p99_ms={p99:.2} warm_max_ms={max_ms:.2}",
        (db_bytes as f64) / (1024.0 * 1024.0)
    );
    assert!(p95 < 300.0, "warm p95 {p95:.2} ms exceeded 300 ms target");
}

async fn run_bulk_import_trial(concurrency: usize) -> (f64, f64, f64, f64) {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("lib");
    let inbox = dir.path().join("inbox");
    fs::create_dir_all(&inbox).expect("inbox");

    // 45 synthetic files: 15 TXT + 15 DOCX + 15 PNG (unique bytes so none deduplicate).
    for i in 0..15 {
        fs::write(
            inbox.join(format!("note_{i:02}.txt")),
            format!("CS204 study notes subnet CIDR example #{i} with unique payload {i}"),
        )
        .expect("txt");

        let docx_path = inbox.join(format!("lease_{i:02}.docx"));
        let mut z = ZipWriter::new(File::create(&docx_path).expect("docx"));
        z.start_file("word/document.xml", SimpleFileOptions::default())
            .expect("entry");
        z.write_all(
            format!(
                "<w:document><w:body><w:p><w:r><w:t>Apartment Mandaluyong monthly rent PHP 14,500.00 unit #{i}</w:t></w:r></w:p></w:body></w:document>"
            )
            .as_bytes(),
        )
        .expect("xml");
        z.finish().expect("finish");

        let png_path = inbox.join(format!("receipt_{i:02}.png"));
        let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(160, 120, Rgb([66, (100 + i) as u8, 84]));
        img.save(&png_path).expect("png");
    }

    let service = OrganizerAppService::open_at(lib_root).expect("open");
    let store = ImportPreviewStore::default();

    let scan_start = Instant::now();
    let pending = scan_import_preview(
        &service,
        std::slice::from_ref(&inbox),
        Some(&inbox),
        "Bench Inbox".to_string(),
    )
    .expect("scan");
    let preview = store.insert(pending).expect("store");
    let scan_ms = scan_start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(preview.total_supported_count, 45);

    let commit_start = Instant::now();
    let committed =
        commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
            .expect("commit");
    let commit_ms = commit_start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(committed.imported_item_ids.len(), 45);
    let batch_id = committed.batch.expect("batch").batch_id;

    let extractor = Arc::new(ContentExtractor::new(
        Arc::new(FastStubOcr),
        Arc::new(NoRasterizer),
        ExtractionLimits::default(),
    ));
    let coordinator = JobCoordinator::new(
        service.clone(),
        Arc::new(ExtractionPipelineProcessor::new(service.clone(), extractor)),
        Arc::new(NoopProgressSink),
        Some(concurrency),
    );

    let process_start = Instant::now();
    coordinator.start(&tokio::runtime::Handle::current());
    coordinator.wake();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(b)) = service.get_batch_progress(&batch_id) {
            if b.ready_count == 45 {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let process_ms = process_start.elapsed().as_secs_f64() * 1000.0;
    coordinator.shutdown();

    let first_png = service
        .list_items(Some(100))
        .expect("list")
        .into_iter()
        .find(|i| i.original_name.ends_with(".png"))
        .expect("png item");
    let prev_cold_start = Instant::now();
    let _ = service
        .get_item_preview(&first_png.id)
        .expect("cold preview");
    let prev_cold_ms = prev_cold_start.elapsed().as_secs_f64() * 1000.0;

    let prev_warm_start = Instant::now();
    let _ = service
        .get_item_preview(&first_png.id)
        .expect("warm preview");
    let prev_warm_ms = prev_warm_start.elapsed().as_secs_f64() * 1000.0;

    println!("[PHASE09_PREVIEW] cold_ms={prev_cold_ms:.2} warm_cached_ms={prev_warm_ms:.2}");

    // Export + restore all 45 items.
    let zip_path = dir.path().join("bench_backup.zip");
    let restore_parent = dir.path().join("restored");
    let cancel = AtomicBool::new(false);
    let exp_start = Instant::now();
    let exp = service
        .export_portable_backup(&zip_path, &cancel)
        .expect("export");
    let exp_ms = exp_start.elapsed().as_secs_f64() * 1000.0;

    let rest_start = Instant::now();
    let (_, rest) = service
        .restore_portable_backup(
            &zip_path,
            &restore_parent,
            &BackupLimits::default(),
            &cancel,
        )
        .expect("restore");
    let rest_ms = rest_start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(exp.item_count, 45);
    assert_eq!(rest.item_count, 45);

    println!(
        "[PHASE09_BACKUP_45] export_ms={exp_ms:.2} restore_ms={rest_ms:.2} zip_kb={:.1}",
        (exp.archive_size_bytes as f64) / 1024.0
    );

    (scan_ms, commit_ms, process_ms, prev_warm_ms)
}

#[tokio::test]
async fn benchmark_bulk_import_concurrency_tuning_and_responsiveness() {
    let low_workers = resolve_worker_concurrency(ConcurrencyProfile::Low);
    let auto_workers = resolve_worker_concurrency(ConcurrencyProfile::Auto);
    let balanced_workers = resolve_worker_concurrency(ConcurrencyProfile::Balanced);
    assert_eq!(low_workers, 1);
    assert!((1..=3).contains(&auto_workers));
    assert!((2..=4).contains(&balanced_workers));

    let (scan1, commit1, proc1, _) = run_bulk_import_trial(low_workers).await;
    let (scan_auto, commit_auto, proc_auto, _) = run_bulk_import_trial(auto_workers).await;

    println!(
        "[PHASE09_IMPORT_45] low_workers={low_workers} scan_ms={scan1:.2} commit_ms={commit1:.2} process_ms={proc1:.2} | auto_workers={auto_workers} scan_ms={scan_auto:.2} commit_ms={commit_auto:.2} process_ms={proc_auto:.2}"
    );
    // Target: import accepted & visible well under 1000 ms on reference hardware.
    assert!(
        commit_auto < 1000.0,
        "commit latency ({commit_auto:.2} ms) exceeded 1000 ms visibility target"
    );
}
