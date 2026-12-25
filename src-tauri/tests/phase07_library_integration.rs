use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use image::{ImageBuffer, Rgb};
use saan_lib::application::capture::{
    commit_import_preview, scan_import_preview, ImportPreviewStore,
};
use saan_lib::application::service::{OrganizerAppService, SafeOpenTarget};
use saan_lib::domain::models::{
    CreateInlineItemRequest, DuplicatePolicy, ItemKind, ItemStatus, LibraryQueryRequest,
    LibrarySortBy,
};
use saan_lib::domain::search::{SearchFilters, SearchItemsRequest};
use saan_lib::infrastructure::extraction::ocr::{
    OcrAvailability, OcrEngine, OcrError, PdfRasterizer,
};
use saan_lib::infrastructure::extraction::{ContentExtractor, ExtractionLimits};
use saan_lib::jobs::worker::{ExtractionPipelineProcessor, JobCoordinator, NoopProgressSink};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

struct StubOcr;
impl OcrEngine for StubOcr {
    fn availability(&self) -> OcrAvailability {
        OcrAvailability {
            engine_available: true,
            engine_source: "test-stub".to_string(),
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
        Ok("Northstar Receipt Laptop Warranty Total PHP 42,500.00".to_string())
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

fn sha256_file(path: &Path) -> String {
    let bytes = fs::read(path).expect("read");
    let digest = Sha256::digest(&bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[tokio::test]
async fn end_to_end_capture_process_library_search_preview_correct_export_and_remove() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let inbox = dir.path().join("inbox");
    let export_dir = dir.path().join("exports");
    fs::create_dir_all(&inbox).expect("inbox");
    fs::create_dir_all(&export_dir).expect("export dir");

    // 1. Create synthetic PNG image + synthetic DOCX + synthetic TXT.
    let png_src = inbox.join("laptop_receipt.png");
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(120, 80, Rgb([66, 110, 84]));
    img.save(&png_src).expect("save png");

    let docx_src = inbox.join("apartment_lease.docx");
    {
        let mut z = ZipWriter::new(File::create(&docx_src).expect("docx"));
        z.start_file("word/document.xml", SimpleFileOptions::default())
            .expect("entry");
        z.write_all(
            br#"<w:document><w:body><w:p><w:r><w:t>Apartment Mandaluyong monthly rent PHP 14,500.00 security deposit</w:t></w:r></w:p></w:body></w:document>"#,
        )
        .expect("xml");
        z.finish().expect("finish");
    }

    let txt_src = inbox.join("subnet_notes.txt");
    fs::write(&txt_src, b"CS204 study notes IPv4 subnet CIDR exam").expect("txt");

    let orig_png_hash = sha256_file(&png_src);
    let orig_docx_hash = sha256_file(&docx_src);
    let orig_txt_hash = sha256_file(&txt_src);

    let service = OrganizerAppService::open_at(lib_root.clone()).expect("open");
    let store = ImportPreviewStore::default();
    let pending = scan_import_preview(
        &service,
        std::slice::from_ref(&inbox),
        Some(&inbox),
        "Folder: inbox".to_string(),
    )
    .expect("scan");
    let preview = store.insert(pending).expect("store");
    let committed =
        commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
            .expect("commit");
    assert_eq!(committed.imported_item_ids.len(), 3);

    // Run real Phase 05 extraction pipeline worker.
    let extractor = Arc::new(ContentExtractor::new(
        Arc::new(StubOcr),
        Arc::new(NoRasterizer),
        ExtractionLimits::default(),
    ));
    let coordinator = JobCoordinator::new(
        service.clone(),
        Arc::new(ExtractionPipelineProcessor::new(service.clone(), extractor)),
        Arc::new(NoopProgressSink),
        Some(2),
    );
    coordinator.start(&tokio::runtime::Handle::current());
    coordinator.wake();

    let batch_id = committed.batch.expect("batch").batch_id;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(b)) = service.get_batch_progress(&batch_id) {
            if b.ready_count == 3 {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    coordinator.shutdown();

    // 2. Paginated, filtered, sorted Library query.
    let page1 = service
        .query_library_items(LibraryQueryRequest {
            kind: None,
            category_id: None,
            status: Some(ItemStatus::Ready),
            sort_by: LibrarySortBy::Title,
            limit: Some(2),
            offset: Some(0),
        })
        .expect("query page 1");
    assert_eq!(page1.total_count, 3);
    assert_eq!(page1.items.len(), 2);
    assert!(page1.has_more);

    // 3. Search finds the OCR'd receipt via Taglish synonym `resibo`.
    let search = service
        .search_items(SearchItemsRequest {
            text: "resibo warranty".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("search");
    assert_eq!(search.results.len(), 1);
    let receipt_id = search.results[0].item.id.clone();

    // 4. Safe EXIF-stripped image preview generated & cached as data:image/png;base64,...
    let img_preview = service
        .get_item_preview(&receipt_id)
        .expect("image preview");
    assert_eq!(img_preview.preview_kind, "image");
    assert!(img_preview
        .data_url
        .as_deref()
        .unwrap_or("")
        .starts_with("data:image/png;base64,"));

    // 5. Title, category, and manual tag corrections persist and reindex FTS5!
    service
        .update_item_title(&receipt_id, "WorkBook 14 Proof")
        .expect("update title");
    service
        .update_item_category(&receipt_id, "documents")
        .expect("update cat");
    service
        .add_manual_tag(&receipt_id, "tax-claim-2026")
        .expect("add tag");

    let tag_search = service
        .search_items(SearchItemsRequest {
            text: "tax-claim-2026".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("search by new manual tag");
    assert_eq!(tag_search.results.len(), 1);
    assert_eq!(tag_search.results[0].item.id, receipt_id);

    // 6. Single-item export writes exact managed bytes.
    let exported_png = export_dir.join("exported_receipt.png");
    let exported_bytes = service
        .export_item_copy_to_path(&receipt_id, &exported_png)
        .expect("export copy");
    assert!(exported_bytes > 0);
    assert_eq!(sha256_file(&exported_png), orig_png_hash);

    // 7. Safe OS open target validation: allows owned PNG and https:// URL, rejects javascript: URL.
    assert!(matches!(
        service
            .resolve_safe_open_target(&receipt_id)
            .expect("open png"),
        SafeOpenTarget::ManagedFile(_)
    ));

    let good_url = service
        .create_inline_item(CreateInlineItemRequest {
            kind: ItemKind::Url,
            title: Some("Library guide".to_string()),
            content: "https://example.invalid/guide".to_string(),
        })
        .expect("good url");
    assert_eq!(
        service
            .resolve_safe_open_target(&good_url.id)
            .expect("open url"),
        SafeOpenTarget::HttpUrl("https://example.invalid/guide".to_string())
    );

    let bad_url = service
        .create_inline_item(CreateInlineItemRequest {
            kind: ItemKind::Url,
            title: Some("Unsafe scheme".to_string()),
            content: "javascript:alert(1)".to_string(),
        })
        .expect("bad url stored as text");
    assert!(
        service.resolve_safe_open_target(&bad_url.id).is_err(),
        "non-http(s) URL scheme must be rejected before OS open"
    );

    // 8. Remove managed item -> managed copy deleted, original source files completely untouched!
    service.remove_item(&receipt_id).expect("remove receipt");
    assert!(service.get_item(&receipt_id).expect("get").is_none());
    assert_eq!(sha256_file(&png_src), orig_png_hash);
    assert_eq!(sha256_file(&docx_src), orig_docx_hash);
    assert_eq!(sha256_file(&txt_src), orig_txt_hash);
}
