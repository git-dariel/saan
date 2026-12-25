use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saan_lib::application::capture::{
    commit_import_preview, scan_import_preview, ImportPreviewStore,
};
use saan_lib::application::service::OrganizerAppService;
use saan_lib::domain::models::{
    BatchProgressSnapshot, CreateInlineItemRequest, DuplicatePolicy, ExclusionReason, ItemKind,
    ItemStatus, LibraryItem, UpdateSettingsRequest,
};
use saan_lib::infrastructure::db::Database;
use saan_lib::jobs::worker::{
    BaselineFileVerifier, JobCoordinator, JobOutcome, JobProcessor, NoopProgressSink, ProgressSink,
};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

fn sha256_file(path: &Path) -> String {
    let bytes = fs::read(path).expect("read file");
    let digest = Sha256::digest(&bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[derive(Default)]
struct CollectingSink {
    events: Mutex<Vec<BatchProgressSnapshot>>,
}

impl ProgressSink for CollectingSink {
    fn emit_batch_progress(&self, snapshot: &BatchProgressSnapshot) {
        self.events.lock().unwrap().push(snapshot.clone());
    }
}

async fn wait_until<F>(timeout: Duration, mut pred: F) -> bool
where
    F: FnMut() -> bool,
{
    let start = tokio::time::Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    pred()
}

#[tokio::test]
async fn folder_preview_commit_worker_partial_success_and_source_safety() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let inbox = dir.path().join("inbox");
    fs::create_dir_all(&inbox).expect("inbox");

    // 1. Valid UTF-8 text file
    let txt_path = inbox.join("subnet_notes.txt");
    fs::write(&txt_path, b"IPv4 networking subnet study note /24").expect("write txt");
    // 2. Exact duplicate of txt_path inside the same folder
    let dup_txt_path = inbox.join("subnet_notes_copy.txt");
    fs::write(&dup_txt_path, b"IPv4 networking subnet study note /24").expect("write dup");
    // 3. Valid PNG header
    let png_path = inbox.join("receipt_photo.png");
    let mut png_bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    png_bytes.extend_from_slice(b"synthetic-png-payload");
    fs::write(&png_path, &png_bytes).expect("write png");
    // 4. Corrupted PDF (bad signature) -> should fail verification cleanly while staying filename-searchable
    let bad_pdf_path = inbox.join("corrupted_scan.pdf");
    fs::write(&bad_pdf_path, b"NOT_A_VALID_PDF_HEADER").expect("write bad pdf");
    // 5. Unsupported binary extension -> excluded during preview
    let exe_path = inbox.join("installer.exe");
    fs::write(&exe_path, b"MZfakebinary").expect("write exe");
    // 6. Oversized file (> 1 MB setting) -> excluded during preview
    let big_path = inbox.join("huge.txt");
    fs::write(&big_path, vec![b'x'; 1_200_000]).expect("write big");

    let original_hashes = [
        (&txt_path, sha256_file(&txt_path)),
        (&dup_txt_path, sha256_file(&dup_txt_path)),
        (&png_path, sha256_file(&png_path)),
        (&bad_pdf_path, sha256_file(&bad_pdf_path)),
        (&exe_path, sha256_file(&exe_path)),
    ];

    let service = OrganizerAppService::open_at(lib_root.clone()).expect("open service");
    service
        .update_settings(UpdateSettingsRequest {
            max_import_file_mb: Some(1),
            ..Default::default()
        })
        .expect("set 1MB limit");

    let store = ImportPreviewStore::default();
    let pending = scan_import_preview(
        &service,
        std::slice::from_ref(&inbox),
        Some(&inbox),
        "Folder: inbox".to_string(),
    )
    .expect("scan preview");
    let preview = store.insert(pending).expect("store preview");

    assert_eq!(preview.total_supported_count, 4);
    assert_eq!(preview.duplicate_count, 1);
    assert_eq!(preview.excluded_count, 2);
    assert!(
        preview
            .exclusions
            .iter()
            .any(|e| e.display_name == "installer.exe"
                && e.reason == ExclusionReason::UnsupportedType)
    );
    assert!(preview
        .exclusions
        .iter()
        .any(|e| e.display_name == "huge.txt" && e.reason == ExclusionReason::SizeLimitExceeded));

    // Nothing should be persisted before explicit commit.
    assert_eq!(service.list_items(None).expect("list").len(), 0);

    let committed =
        commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
            .expect("commit preview");

    assert_eq!(committed.imported_item_ids.len(), 3);
    assert_eq!(committed.skipped_duplicates, 1);
    assert!(committed.failures.is_empty());

    let initial_batch = committed.batch.expect("batch created");
    assert_eq!(initial_batch.total_count, 3);
    assert_eq!(initial_batch.queued_count, 3);

    // Items must be immediately visible in SQLite BEFORE worker starts!
    let immediate_items = service.list_items(None).expect("immediate items");
    assert_eq!(immediate_items.len(), 3);
    assert!(immediate_items
        .iter()
        .all(|i| i.status == ItemStatus::Queued));

    // Start bounded worker and verify real-time progress events & honest final states.
    let sink = Arc::new(CollectingSink::default());
    let coordinator = JobCoordinator::new(
        service.clone(),
        Arc::new(BaselineFileVerifier),
        sink.clone(),
        Some(2),
    );
    coordinator.start(&tokio::runtime::Handle::current());
    coordinator.wake();

    let batch_id = initial_batch.batch_id.clone();
    let finished = wait_until(Duration::from_secs(5), || {
        service
            .get_batch_progress(&batch_id)
            .ok()
            .flatten()
            .map(|b| b.queued_count == 0 && b.processing_count == 0)
            .unwrap_or(false)
    })
    .await;
    assert!(finished, "background worker must finish all queued jobs");
    coordinator.shutdown();

    let final_batch = service
        .get_batch_progress(&batch_id)
        .expect("batch")
        .expect("exists");
    assert_eq!(final_batch.ready_count, 1); // subnet_notes.txt
    assert_eq!(final_batch.partial_count, 1); // receipt_photo.png
    assert_eq!(final_batch.failed_count, 1); // corrupted_scan.pdf
    assert!(
        !sink.events.lock().unwrap().is_empty(),
        "progress events must be emitted"
    );

    // Verify FTS5 indexed both text content AND filename of failed PDF.
    let db = Database::open(&lib_root.join("library.db")).expect("raw db");
    let text_hits: i64 = db
        .conn()
        .query_row(
            "SELECT COUNT(1) FROM items_fts WHERE items_fts MATCH 'subnet'",
            [],
            |r| r.get(0),
        )
        .expect("fts text query");
    assert_eq!(text_hits, 1);

    let failed_pdf_hits: i64 = db
        .conn()
        .query_row(
            "SELECT COUNT(1) FROM items_fts WHERE items_fts MATCH 'corrupted'",
            [],
            |r| r.get(0),
        )
        .expect("fts failed filename query");
    assert_eq!(failed_pdf_hits, 1);

    // Verify EVERY original source file is completely unchanged!
    for (path, expected_hash) in &original_hashes {
        assert!(path.exists(), "source file must remain untouched");
        assert_eq!(&sha256_file(path), expected_hash);
    }
}

struct ControlledProcessor {
    started_count: Arc<AtomicUsize>,
    release_first: Arc<AtomicBool>,
    fail_on_first_attempt: bool,
}

impl JobProcessor for ControlledProcessor {
    fn process(
        &self,
        _item: &LibraryItem,
        _managed_path: &Path,
        cancelled: &AtomicBool,
    ) -> JobOutcome {
        let idx = self.started_count.fetch_add(1, Ordering::SeqCst);
        if idx == 0 {
            while !self.release_first.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            if self.fail_on_first_attempt {
                return JobOutcome::simple(
                    ItemStatus::Failed,
                    Some("Simulated transient error".to_string()),
                    Some("SIMULATED_TRANSIENT".to_string()),
                    None,
                    None,
                );
            }
            return JobOutcome::simple(
                ItemStatus::Ready,
                None,
                None,
                Some("Completed item 1".to_string()),
                Some(1),
            );
        }

        if cancelled.load(Ordering::SeqCst) {
            return JobOutcome::simple(
                ItemStatus::Cancelled,
                Some("Cancelled cooperatively".to_string()),
                None,
                None,
                None,
            );
        }

        JobOutcome::simple(
            ItemStatus::Ready,
            None,
            None,
            Some("Completed after retry".to_string()),
            Some(1),
        )
    }
}

#[tokio::test]
async fn cancel_leaves_completed_items_intact_and_retry_completes_remaining() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let src_dir = dir.path().join("src");
    fs::create_dir_all(&src_dir).expect("src");

    let f1 = src_dir.join("one.txt");
    let f2 = src_dir.join("two.txt");
    let f3 = src_dir.join("three.txt");
    fs::write(&f1, b"file one content").expect("f1");
    fs::write(&f2, b"file two content").expect("f2");
    fs::write(&f3, b"file three content").expect("f3");

    let service = OrganizerAppService::open_at(lib_root).expect("open");
    let store = ImportPreviewStore::default();
    let pending = scan_import_preview(
        &service,
        &[f1, f2, f3],
        Some(&src_dir),
        "Selected files".to_string(),
    )
    .expect("scan");
    let preview = store.insert(pending).expect("store");
    let committed =
        commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
            .expect("commit");
    let batch_id = committed.batch.expect("batch").batch_id;

    let started = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(AtomicBool::new(false));
    let processor = Arc::new(ControlledProcessor {
        started_count: started.clone(),
        release_first: release.clone(),
        fail_on_first_attempt: false,
    });

    // Concurrency = 1 so item 1 blocks in-flight while items 2 & 3 stay queued.
    let coordinator = JobCoordinator::new(
        service.clone(),
        processor,
        Arc::new(NoopProgressSink),
        Some(1),
    );
    coordinator.start(&tokio::runtime::Handle::current());
    coordinator.wake();

    let first_started = wait_until(Duration::from_secs(3), || {
        started.load(Ordering::SeqCst) >= 1
    })
    .await;
    assert!(first_started, "first job should start");

    // Cancel remaining queued items while item 1 is running.
    let cancelled_snap = coordinator.cancel_batch(&batch_id).expect("cancel batch");
    assert!(cancelled_snap.cancelled);
    assert_eq!(cancelled_snap.cancelled_count, 2);

    // Let item 1 finish cleanly.
    release.store(true, Ordering::SeqCst);
    let first_done = wait_until(Duration::from_secs(3), || {
        service
            .get_batch_progress(&batch_id)
            .ok()
            .flatten()
            .map(|b| b.ready_count == 1 && b.processing_count == 0)
            .unwrap_or(false)
    })
    .await;
    assert!(first_done, "in-flight item 1 must complete intact");

    let after_cancel = service
        .get_batch_progress(&batch_id)
        .expect("batch")
        .expect("exists");
    assert_eq!(after_cancel.ready_count, 1);
    assert_eq!(after_cancel.cancelled_count, 2);

    // Retry the cancelled items and verify all 3 finish ready.
    coordinator.retry_batch(&batch_id).expect("retry batch");
    let all_done = wait_until(Duration::from_secs(5), || {
        service
            .get_batch_progress(&batch_id)
            .ok()
            .flatten()
            .map(|b| b.ready_count == 3 && b.queued_count == 0 && b.processing_count == 0)
            .unwrap_or(false)
    })
    .await;
    coordinator.shutdown();
    assert!(all_done, "retried items must finish ready");
}

#[tokio::test]
async fn interrupted_job_recovers_and_finishes_after_restart() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let src_dir = dir.path().join("src");
    fs::create_dir_all(&src_dir).expect("src");

    let file = src_dir.join("restart_doc.txt");
    fs::write(&file, b"Recovered content after app restart").expect("write");

    let batch_id: String;
    // Session 1: commit and claim job into `processing`, then simulate crash (drop service).
    {
        let service = OrganizerAppService::open_at(lib_root.clone()).expect("open s1");
        let store = ImportPreviewStore::default();
        let pending = scan_import_preview(&service, &[file], Some(&src_dir), "Files".to_string())
            .expect("scan");
        let preview = store.insert(pending).expect("store");
        let committed =
            commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
                .expect("commit");
        batch_id = committed.batch.expect("batch").batch_id;

        let claimed = service
            .claim_next_queued_job()
            .expect("claim")
            .expect("job claimed");
        assert_eq!(claimed.attempts, 1);
        // Simulate abrupt crash before `finish_job` runs!
    }

    // Session 2: reopen, run startup recovery, start worker, verify job finishes cleanly!
    {
        let service = OrganizerAppService::open_at(lib_root).expect("open s2");
        let recovery = service.run_startup_recovery().expect("recovery");
        assert_eq!(recovery.interrupted_jobs_reset, 1);

        let coordinator = JobCoordinator::new(
            service.clone(),
            Arc::new(BaselineFileVerifier),
            Arc::new(NoopProgressSink),
            Some(1),
        );
        coordinator.start(&tokio::runtime::Handle::current());
        coordinator.wake();

        let done = wait_until(Duration::from_secs(5), || {
            service
                .get_batch_progress(&batch_id)
                .ok()
                .flatten()
                .map(|b| b.ready_count == 1)
                .unwrap_or(false)
        })
        .await;
        coordinator.shutdown();
        assert!(done, "recovered job must finish ready after restart");
    }
}

#[test]
fn partial_commit_failure_and_offline_url_capture() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let src_dir = dir.path().join("src");
    fs::create_dir_all(&src_dir).expect("src");

    let good = src_dir.join("good.txt");
    let vanishing = src_dir.join("vanish.txt");
    fs::write(&good, b"surviving file").expect("good");
    fs::write(&vanishing, b"deleted before commit").expect("vanish");

    let service = OrganizerAppService::open_at(lib_root).expect("open");
    let store = ImportPreviewStore::default();
    let pending = scan_import_preview(
        &service,
        &[good, vanishing.clone()],
        Some(&src_dir),
        "Files".to_string(),
    )
    .expect("scan");
    let preview = store.insert(pending).expect("store");

    // Simulate file disappearing / permission failure after preview before commit.
    fs::remove_file(&vanishing).expect("delete vanishing");

    let result =
        commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
            .expect("partial commit should succeed cleanly");
    assert_eq!(result.imported_item_ids.len(), 1);
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].display_name, "vanish.txt");

    // Offline URL capture: never performs network fetch even for `.invalid` host.
    let url_item = service
        .create_inline_item(CreateInlineItemRequest {
            kind: ItemKind::Url,
            title: None,
            content: "https://unreachable-offline-host.invalid/receipt/123".to_string(),
        })
        .expect("url saved offline");
    assert_eq!(url_item.kind, ItemKind::Url);
    assert_eq!(url_item.category_id, "links");
    assert_eq!(url_item.status, ItemStatus::Ready);
}
