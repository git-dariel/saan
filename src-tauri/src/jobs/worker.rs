use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, Semaphore};

use crate::application::service::OrganizerAppService;
use crate::domain::classification::{classify_and_extract, ExtractedField};
use crate::domain::error::AppResult;
use crate::domain::models::{
    BatchProgressSnapshot, ConcurrencyProfile, ItemKind, ItemStatus, LibraryItem,
    OcrLanguagePreference,
};
use crate::infrastructure::extraction::{ContentExtractor, EXTRACTION_VERSION};

const MAX_TEXT_EXTRACT_BYTES: usize = 512 * 1024;

/// Computes bounded worker concurrency using measured local logical CPU cores
/// without any telemetry or fixed-RAM speed promises.
pub fn resolve_worker_concurrency(profile: ConcurrencyProfile) -> usize {
    let logical_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    match profile {
        ConcurrencyProfile::Low => 1,
        ConcurrencyProfile::Auto => match logical_cores {
            0..=2 => 1,
            3..=6 => 2,
            _ => 3,
        },
        ConcurrencyProfile::Balanced => match logical_cores {
            0..=4 => 2,
            _ => 4,
        },
    }
}

#[derive(Debug, Clone)]
pub struct JobOutcome {
    pub final_state: ItemStatus,
    pub status_note: Option<String>,
    pub safe_error_code: Option<String>,
    pub extracted_text: Option<String>,
    pub extraction_version: Option<i64>,
    pub suggested_category_id: Option<String>,
    pub rule_tags: Option<Vec<String>>,
    pub extracted_fields: Option<Vec<ExtractedField>>,
}

impl JobOutcome {
    pub fn simple(
        final_state: ItemStatus,
        status_note: Option<String>,
        safe_error_code: Option<String>,
        extracted_text: Option<String>,
        extraction_version: Option<i64>,
    ) -> Self {
        Self {
            final_state,
            status_note,
            safe_error_code,
            extracted_text,
            extraction_version,
            suggested_category_id: None,
            rule_tags: None,
            extracted_fields: None,
        }
    }
}

/// Pluggable per-item processor run on a blocking worker thread.
pub trait JobProcessor: Send + Sync + 'static {
    fn process(
        &self,
        item: &LibraryItem,
        managed_path: &Path,
        cancelled: &AtomicBool,
    ) -> JobOutcome;
}

/// Sink for emitting real-time batch progress snapshots (Tauri events in app, collector in tests).
pub trait ProgressSink: Send + Sync + 'static {
    fn emit_batch_progress(&self, snapshot: &BatchProgressSnapshot);
}

pub struct NoopProgressSink;

impl ProgressSink for NoopProgressSink {
    fn emit_batch_progress(&self, _snapshot: &BatchProgressSnapshot) {}
}

/// Phase 05 production processor: runs bounded TXT/DOCX/PDF/Image+OCR extraction
/// followed by deterministic rule-based classification and literal field extraction.
pub struct ExtractionPipelineProcessor {
    service: OrganizerAppService,
    extractor: Arc<ContentExtractor>,
}

impl ExtractionPipelineProcessor {
    pub fn new(service: OrganizerAppService, extractor: Arc<ContentExtractor>) -> Self {
        Self { service, extractor }
    }
}

impl JobProcessor for ExtractionPipelineProcessor {
    fn process(
        &self,
        item: &LibraryItem,
        managed_path: &Path,
        cancelled: &AtomicBool,
    ) -> JobOutcome {
        if cancelled.load(Ordering::SeqCst) {
            return JobOutcome::simple(
                ItemStatus::Cancelled,
                Some("Cancelled before extraction finished.".to_string()),
                None,
                None,
                None,
            );
        }

        let ocr_lang = self
            .service
            .get_settings()
            .map(|s| match s.ocr_language {
                OcrLanguagePreference::Eng => "eng",
                OcrLanguagePreference::EngFil => "eng+fil",
            })
            .unwrap_or("eng");

        let res = self.extractor.extract(
            item.kind,
            managed_path,
            ocr_lang,
            self.service.storage().staging_dir(),
            cancelled,
        );

        if res.status == ItemStatus::Cancelled {
            return JobOutcome::simple(ItemStatus::Cancelled, res.status_note, None, None, None);
        }

        let classification = classify_and_extract(
            item.kind,
            &item.display_title,
            &item.original_name,
            &res.extracted_text,
        );

        JobOutcome {
            final_state: res.status,
            status_note: res.status_note,
            safe_error_code: res.safe_error_code,
            extracted_text: Some(res.extracted_text),
            extraction_version: Some(EXTRACTION_VERSION),
            suggested_category_id: Some(classification.category_id),
            rule_tags: Some(classification.suggested_tags),
            extracted_fields: Some(classification.extracted_fields),
        }
    }
}

/// Phase 04 baseline file verifier (retained for isolated Phase 04 regression tests).
pub struct BaselineFileVerifier;

impl JobProcessor for BaselineFileVerifier {
    fn process(
        &self,
        item: &LibraryItem,
        managed_path: &Path,
        cancelled: &AtomicBool,
    ) -> JobOutcome {
        if cancelled.load(Ordering::SeqCst) {
            return JobOutcome::simple(
                ItemStatus::Cancelled,
                Some("Cancelled before processing finished.".to_string()),
                None,
                None,
                None,
            );
        }

        let mut file = match File::open(managed_path) {
            Ok(f) => f,
            Err(_) => {
                return JobOutcome::simple(
                    ItemStatus::Failed,
                    Some(
                        "Managed file could not be opened. Still searchable by filename."
                            .to_string(),
                    ),
                    Some("MANAGED_FILE_UNREADABLE".to_string()),
                    None,
                    None,
                );
            }
        };

        if cancelled.load(Ordering::SeqCst) {
            return JobOutcome::simple(
                ItemStatus::Cancelled,
                Some("Cancelled before processing finished.".to_string()),
                None,
                None,
                None,
            );
        }

        match item.kind {
            ItemKind::Text => {
                let mut buf = Vec::new();
                let mut limited = file.take((MAX_TEXT_EXTRACT_BYTES + 1) as u64);
                if limited.read_to_end(&mut buf).is_err() {
                    return JobOutcome::simple(
                        ItemStatus::Failed,
                        Some("Could not read text file. Still searchable by filename.".to_string()),
                        Some("TEXT_READ_FAILED".to_string()),
                        None,
                        None,
                    );
                }
                let truncated = buf.len() > MAX_TEXT_EXTRACT_BYTES;
                if truncated {
                    buf.truncate(MAX_TEXT_EXTRACT_BYTES);
                }
                if buf.contains(&0u8) {
                    return JobOutcome::simple(
                        ItemStatus::Failed,
                        Some(
                            "File contains binary data rather than plain text. Searchable by filename."
                                .to_string(),
                        ),
                        Some("INVALID_TEXT_ENCODING".to_string()),
                        None,
                        None,
                    );
                }
                match String::from_utf8(buf) {
                    Ok(text) => JobOutcome::simple(
                        if truncated {
                            ItemStatus::Partial
                        } else {
                            ItemStatus::Ready
                        },
                        if truncated {
                            Some("Large text file indexed up to 512 KB limit.".to_string())
                        } else {
                            None
                        },
                        None,
                        Some(text),
                        Some(1),
                    ),
                    Err(_) => JobOutcome::simple(
                        ItemStatus::Partial,
                        Some(
                            "Unsupported text encoding (non-UTF-8). Still searchable by filename."
                                .to_string(),
                        ),
                        Some("UNSUPPORTED_TEXT_ENCODING".to_string()),
                        None,
                        Some(1),
                    ),
                }
            }
            ItemKind::Image | ItemKind::Pdf | ItemKind::Docx => {
                let mut header = [0u8; 8];
                let n = file.read(&mut header).unwrap_or(0);
                let valid_signature = match item.kind {
                    ItemKind::Image => {
                        let is_png = n >= 8
                            && header[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
                        let is_jpeg = n >= 3 && header[..3] == [0xFF, 0xD8, 0xFF];
                        is_png || is_jpeg
                    }
                    ItemKind::Pdf => n >= 5 && &header[..5] == b"%PDF-",
                    ItemKind::Docx => n >= 4 && &header[..4] == b"PK\x03\x04",
                    _ => true,
                };

                if !valid_signature {
                    return JobOutcome::simple(
                        ItemStatus::Failed,
                        Some(
                            "File signature does not match its format. Still searchable by filename."
                                .to_string(),
                        ),
                        Some("INVALID_FILE_SIGNATURE".to_string()),
                        None,
                        None,
                    );
                }

                JobOutcome::simple(
                    ItemStatus::Partial,
                    Some("Managed copy saved and verified.".to_string()),
                    None,
                    None,
                    Some(0),
                )
            }
            ItemKind::Note | ItemKind::Url => {
                JobOutcome::simple(ItemStatus::Ready, None, None, None, Some(1))
            }
        }
    }
}

/// Durable, bounded-concurrency background job coordinator powered by Tokio.
#[derive(Clone)]
pub struct JobCoordinator {
    service: OrganizerAppService,
    processor: Arc<dyn JobProcessor>,
    sink: Arc<dyn ProgressSink>,
    semaphore: Arc<Semaphore>,
    notify: Arc<Notify>,
    cancel_tokens: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    shutdown: Arc<AtomicBool>,
}

impl JobCoordinator {
    pub fn new(
        service: OrganizerAppService,
        processor: Arc<dyn JobProcessor>,
        sink: Arc<dyn ProgressSink>,
        max_concurrency: Option<usize>,
    ) -> Self {
        let concurrency = max_concurrency
            .unwrap_or_else(|| resolve_worker_concurrency(ConcurrencyProfile::Auto))
            .clamp(1, 8);
        Self {
            service,
            processor,
            sink,
            semaphore: Arc::new(Semaphore::new(concurrency)),
            notify: Arc::new(Notify::new()),
            cancel_tokens: Arc::new(Mutex::new(HashMap::new())),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn wake(&self) {
        self.notify.notify_one();
    }

    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    fn cancel_token_for(&self, batch_id: &str) -> Arc<AtomicBool> {
        let mut map = self
            .cancel_tokens
            .lock()
            .expect("cancel_tokens mutex poisoned");
        map.entry(batch_id.to_string())
            .or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone()
    }

    pub fn cancel_batch(&self, batch_id: &str) -> AppResult<BatchProgressSnapshot> {
        let token = self.cancel_token_for(batch_id);
        token.store(true, Ordering::SeqCst);
        let snapshot = self.service.cancel_batch_jobs(batch_id)?;
        self.sink.emit_batch_progress(&snapshot);
        Ok(snapshot)
    }

    pub fn retry_batch(&self, batch_id: &str) -> AppResult<BatchProgressSnapshot> {
        let token = self.cancel_token_for(batch_id);
        token.store(false, Ordering::SeqCst);
        let (snapshot, requeued) = self.service.retry_batch_jobs(batch_id)?;
        self.sink.emit_batch_progress(&snapshot);
        if requeued > 0 {
            self.wake();
        }
        Ok(snapshot)
    }

    pub fn reprocess_item(&self, item_id: &str) -> AppResult<String> {
        let job_id = self.service.enqueue_reprocess_job(item_id)?;
        self.wake();
        Ok(job_id)
    }

    pub fn reprocess_incomplete_items(&self) -> AppResult<Option<BatchProgressSnapshot>> {
        let snapshot = self.service.enqueue_reprocess_incomplete_items()?;
        if let Some(ref snap) = snapshot {
            self.sink.emit_batch_progress(snap);
            self.wake();
        }
        Ok(snapshot)
    }

    /// Spawns the background coordinator loop onto the given Tokio runtime.
    pub fn start(&self, handle: &tokio::runtime::Handle) {
        let coordinator = self.clone();
        handle.spawn(async move {
            loop {
                if coordinator.shutdown.load(Ordering::SeqCst) {
                    break;
                }

                let Ok(permit) = coordinator.semaphore.clone().acquire_owned().await else {
                    break;
                };

                if coordinator.shutdown.load(Ordering::SeqCst) {
                    drop(permit);
                    break;
                }

                let svc_for_claim = coordinator.service.clone();
                let claimed =
                    tokio::task::spawn_blocking(move || svc_for_claim.claim_next_queued_job())
                        .await
                        .ok()
                        .and_then(|res| res.ok())
                        .flatten();

                let Some(job) = claimed else {
                    drop(permit);
                    coordinator.notify.notified().await;
                    continue;
                };

                if let Some(ref batch_id) = job.batch_id {
                    if let Ok(Some(snap)) = coordinator.service.get_batch_progress(batch_id) {
                        coordinator.sink.emit_batch_progress(&snap);
                    }
                }

                let cancel_flag = job
                    .batch_id
                    .as_deref()
                    .map(|bid| coordinator.cancel_token_for(bid))
                    .unwrap_or_else(|| Arc::new(AtomicBool::new(false)));

                let svc = coordinator.service.clone();
                let processor = coordinator.processor.clone();
                let sink = coordinator.sink.clone();
                let wake_notify = coordinator.notify.clone();

                tokio::spawn(async move {
                    let _permit = permit;
                    let batch_id = job.batch_id.clone();
                    let job_id = job.job_id.clone();
                    let item_id = job.item_id.clone();

                    let svc_work = svc.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let item_opt = svc_work.get_item(&item_id).ok().flatten();
                        let outcome = match item_opt {
                            Some(item) => match item.managed_relpath.as_deref() {
                                Some(relpath) => {
                                    match svc_work.storage().resolve_managed_path(relpath) {
                                        Ok(path) => processor.process(&item, &path, &cancel_flag),
                                        Err(_) => JobOutcome::simple(
                                            ItemStatus::Failed,
                                            Some(
                                                "Managed copy missing on disk. Searchable by filename."
                                                    .to_string(),
                                            ),
                                            Some("MANAGED_FILE_MISSING".to_string()),
                                            None,
                                            None,
                                        ),
                                    }
                                }
                                None => {
                                    // Reprocessing inline Note or URL: re-run classification without touching user overrides.
                                    let cls = classify_and_extract(
                                        item.kind,
                                        &item.display_title,
                                        &item.original_name,
                                        &item.extracted_text,
                                    );
                                    JobOutcome {
                                        final_state: ItemStatus::Ready,
                                        status_note: None,
                                        safe_error_code: None,
                                        extracted_text: None,
                                        extraction_version: Some(EXTRACTION_VERSION),
                                        suggested_category_id: Some(cls.category_id),
                                        rule_tags: Some(cls.suggested_tags),
                                        extracted_fields: Some(cls.extracted_fields),
                                    }
                                }
                            },
                            None => return,
                        };

                        let cancelled_in_db = batch_id
                            .as_deref()
                            .and_then(|bid| svc_work.is_batch_cancelled(bid).ok())
                            .unwrap_or(false);

                        let final_state =
                            if cancelled_in_db && outcome.final_state == ItemStatus::Cancelled {
                                ItemStatus::Cancelled
                            } else {
                                outcome.final_state
                            };

                        let _ = svc_work.finish_job(
                            &job_id,
                            &item_id,
                            final_state,
                            outcome.status_note.as_deref(),
                            outcome.safe_error_code.as_deref(),
                            outcome.extracted_text.as_deref(),
                            outcome.extraction_version,
                            outcome.suggested_category_id.as_deref(),
                            outcome.rule_tags.as_deref(),
                            outcome.extracted_fields.as_deref(),
                        );

                        if let Some(ref bid) = batch_id {
                            if let Ok(Some(snap)) = svc_work.get_batch_progress(bid) {
                                sink.emit_batch_progress(&snap);
                            }
                        }
                    })
                    .await;

                    wake_notify.notify_one();
                });
            }
        });
    }
}
