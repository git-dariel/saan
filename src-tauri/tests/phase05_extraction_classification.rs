use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use image::{ImageBuffer, Rgb};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use saan_lib::application::capture::{
    commit_import_preview, scan_import_preview, ImportPreviewStore,
};
use saan_lib::application::service::OrganizerAppService;
use saan_lib::domain::classification::{classify_and_extract, extract_literal_fields};
use saan_lib::domain::models::{DuplicatePolicy, ItemKind, ItemStatus, TagOrigin};
use saan_lib::infrastructure::db::Database;
use saan_lib::infrastructure::extraction::ocr::{
    install_local_tesseract, validate_ocr_language, OcrAvailability, OcrEngine, OcrError,
    PdfRasterizer,
};
use saan_lib::infrastructure::extraction::{
    ContentExtractor, ExtractionLimits, EXTRACTION_VERSION,
};
use saan_lib::jobs::worker::{ExtractionPipelineProcessor, JobCoordinator, NoopProgressSink};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

struct MockOcr {
    response: Result<String, OcrError>,
}

impl OcrEngine for MockOcr {
    fn availability(&self) -> OcrAvailability {
        OcrAvailability {
            engine_available: self.response.is_ok(),
            engine_source: "synthetic-test-mock".to_string(),
            tessdata_available: true,
            available_languages: vec!["eng".to_string(), "fil".to_string()],
            pdf_rasterizer_available: true,
        }
    }

    fn recognize_image(
        &self,
        _image_path: &Path,
        language: &str,
        _timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<String, OcrError> {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(OcrError::Cancelled);
        }
        validate_ocr_language(language)?;
        self.response.clone()
    }
}

struct MockRasterizer {
    available: bool,
}

impl PdfRasterizer for MockRasterizer {
    fn is_available(&self) -> bool {
        self.available
    }

    fn rasterize_page(
        &self,
        _pdf_path: &Path,
        _page_number: u32,
        output_png: &Path,
        _timeout: Duration,
        cancelled: &AtomicBool,
    ) -> Result<(), OcrError> {
        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(OcrError::Cancelled);
        }
        if !self.available {
            return Err(OcrError::RasterizerUnavailable);
        }
        write_synthetic_png(output_png, 32, 16);
        Ok(())
    }
}

fn write_synthetic_png(path: &Path, width: u32, height: u32) {
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(width, height, Rgb([245, 248, 245]));
    img.save(path).expect("save synthetic png");
}

fn write_synthetic_docx(path: &Path, entries: &[(&str, &[u8])]) {
    let file = File::create(path).expect("create docx");
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();
    for (name, bytes) in entries {
        zip.start_file(*name, options).expect("start zip entry");
        zip.write_all(bytes).expect("write zip entry");
    }
    zip.finish().expect("finish zip");
}

fn write_synthetic_pdf(path: &Path, text: Option<&str>, encrypted: bool) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Courier",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    let operations = if let Some(t) = text {
        vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![50.into(), 700.into()]),
            Operation::new("Tj", vec![Object::string_literal(t)]),
            Operation::new("ET", vec![]),
        ]
    } else {
        vec![]
    };
    let content = Content { operations };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    if encrypted {
        let encrypt_id = doc.add_object(dictionary! {
            "Filter" => "Standard",
            "V" => 1,
            "R" => 2,
            "O" => Object::string_literal("01234567890123456789012345678901"),
            "U" => Object::string_literal("01234567890123456789012345678901"),
            "P" => -4,
        });
        doc.trailer.set("Encrypt", encrypt_id);
    }

    doc.save(path).expect("save synthetic pdf");
}

#[test]
fn docx_extraction_and_malformed_traversal_size_limits() {
    let dir = TempDir::new().expect("temp dir");
    let staging = dir.path().join("staging");
    fs::create_dir_all(&staging).expect("staging");

    let extractor = ContentExtractor::new(
        Arc::new(MockOcr {
            response: Err(OcrError::EngineUnavailable),
        }),
        Arc::new(MockRasterizer { available: false }),
        ExtractionLimits {
            max_docx_uncompressed_bytes: 4096,
            ..Default::default()
        },
    );
    let cancel = AtomicBool::new(false);

    // 1. Valid synthetic DOCX with housing lease content & literal fields.
    let valid_docx = dir.path().join("lease_draft.docx");
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p><w:r><w:t>Studio apartment lease checklist for Mandaluyong.</w:t></w:r></w:p>
            <w:p><w:r><w:t>Monthly rent PHP 14,500.00 due 2026-12-15. Contact landlord@example.invalid.</w:t></w:r></w:p>
          </w:body>
        </w:document>"#;
    write_synthetic_docx(&valid_docx, &[("word/document.xml", xml)]);

    let res = extractor.extract(ItemKind::Docx, &valid_docx, "eng", &staging, &cancel);
    assert_eq!(res.status, ItemStatus::Ready);
    assert!(res
        .extracted_text
        .contains("Studio apartment lease checklist"));
    assert!(res.extracted_text.contains("PHP 14,500.00"));

    let cls = classify_and_extract(
        ItemKind::Docx,
        "Lease Draft",
        "lease_draft.docx",
        &res.extracted_text,
    );
    assert_eq!(cls.category_id, "housing");
    assert!(cls
        .extracted_fields
        .iter()
        .any(|f| f.field == "currency_amount" && f.value == "PHP 14,500.00"));
    assert!(cls
        .extracted_fields
        .iter()
        .any(|f| f.field == "explicit_date" && f.value == "2026-12-15"));
    assert!(cls
        .extracted_fields
        .iter()
        .any(|f| f.field == "email" && f.value == "landlord@example.invalid"));

    // 2. Hostile zip-slip traversal inside DOCX archive.
    let traversal_docx = dir.path().join("evil_traversal.docx");
    write_synthetic_docx(
        &traversal_docx,
        &[("../escape.txt", b"escape"), ("word/document.xml", xml)],
    );
    let trav_res = extractor.extract(ItemKind::Docx, &traversal_docx, "eng", &staging, &cancel);
    assert_eq!(trav_res.status, ItemStatus::Failed);
    assert_eq!(
        trav_res.safe_error_code.as_deref(),
        Some("DOCX_UNSAFE_ARCHIVE_PATH")
    );

    // 3. Oversized uncompressed DOCX (> 4096 bytes test limit).
    let bomb_docx = dir.path().join("oversized.docx");
    let big_xml = format!(
        "<w:document><w:body><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:body></w:document>",
        "A".repeat(8192)
    );
    write_synthetic_docx(&bomb_docx, &[("word/document.xml", big_xml.as_bytes())]);
    let bomb_res = extractor.extract(ItemKind::Docx, &bomb_docx, "eng", &staging, &cancel);
    assert_eq!(bomb_res.status, ItemStatus::Failed);
    assert_eq!(
        bomb_res.safe_error_code.as_deref(),
        Some("DOCX_SIZE_LIMIT_EXCEEDED")
    );

    // 4. Malformed DOCX bytes.
    let bad_docx = dir.path().join("broken.docx");
    fs::write(&bad_docx, b"not a zip archive").expect("write broken");
    let bad_res = extractor.extract(ItemKind::Docx, &bad_docx, "eng", &staging, &cancel);
    assert_eq!(bad_res.status, ItemStatus::Failed);
    assert_eq!(
        bad_res.safe_error_code.as_deref(),
        Some("INVALID_DOCX_ARCHIVE")
    );
}

#[test]
fn digital_encrypted_and_scanned_pdf_extraction_paths() {
    let dir = TempDir::new().expect("temp dir");
    let staging = dir.path().join("staging");
    fs::create_dir_all(&staging).expect("staging");
    let cancel = AtomicBool::new(false);

    // 1. Digital PDF text extraction.
    let digital_pdf = dir.path().join("Alex_Resume_2026.pdf");
    write_synthetic_pdf(
        &digital_pdf,
        Some("Alex Rivera Resume Operations Analyst employment alex.sample@example.invalid"),
        false,
    );

    let extractor_with_ocr = ContentExtractor::new(
        Arc::new(MockOcr {
            response: Ok("Official Resibo Northstar Electronics Total PHP 1,250.00".to_string()),
        }),
        Arc::new(MockRasterizer { available: true }),
        ExtractionLimits::default(),
    );

    let digital_res =
        extractor_with_ocr.extract(ItemKind::Pdf, &digital_pdf, "eng", &staging, &cancel);
    assert_eq!(digital_res.status, ItemStatus::Ready);
    assert!(digital_res.extracted_text.contains("Alex Rivera Resume"));
    assert!(!digital_res.ocr_used);

    // 2. Password-protected / encrypted PDF must NOT be bypassed.
    let encrypted_pdf = dir.path().join("Protected_Statement.pdf");
    write_synthetic_pdf(&encrypted_pdf, Some("Secret"), true);
    let enc_res =
        extractor_with_ocr.extract(ItemKind::Pdf, &encrypted_pdf, "eng", &staging, &cancel);
    assert_eq!(enc_res.status, ItemStatus::Failed);
    assert_eq!(
        enc_res.safe_error_code.as_deref(),
        Some("PDF_PASSWORD_PROTECTED")
    );
    assert!(enc_res.extracted_text.is_empty());

    // 3. Scanned PDF (image-only page) -> rasterizer + OCR fallback succeeds and cleans staging PNG.
    let scanned_pdf = dir.path().join("Scanned_Receipt.pdf");
    write_synthetic_pdf(&scanned_pdf, None, false);
    let scanned_res =
        extractor_with_ocr.extract(ItemKind::Pdf, &scanned_pdf, "eng+fil", &staging, &cancel);
    assert_eq!(scanned_res.status, ItemStatus::Ready);
    assert!(scanned_res.ocr_used);
    assert!(scanned_res.extracted_text.contains("Official Resibo"));
    assert_eq!(
        fs::read_dir(&staging).expect("staging").count(),
        0,
        "temp raster PNG must be cleaned up after OCR"
    );

    // 4. Scanned PDF without rasterizer -> honest failure with diagnostic code.
    let extractor_no_raster = ContentExtractor::new(
        Arc::new(MockOcr {
            response: Err(OcrError::EngineUnavailable),
        }),
        Arc::new(MockRasterizer { available: false }),
        ExtractionLimits::default(),
    );
    let no_raster_res =
        extractor_no_raster.extract(ItemKind::Pdf, &scanned_pdf, "eng", &staging, &cancel);
    assert_eq!(no_raster_res.status, ItemStatus::Failed);
    assert_eq!(
        no_raster_res.safe_error_code.as_deref(),
        Some("SCANNED_PDF_RASTERIZER_UNAVAILABLE")
    );
}

#[test]
fn image_pixel_limits_ocr_failures_cancellation_and_lang_validation() {
    let dir = TempDir::new().expect("temp dir");
    let staging = dir.path().join("staging");
    fs::create_dir_all(&staging).expect("staging");

    let png = dir.path().join("receipt_scan.png");
    write_synthetic_png(&png, 64, 32);

    // Reject command-injection-like OCR language argument.
    assert!(validate_ocr_language("eng --psm 0").is_err());
    assert_eq!(validate_ocr_language("eng+fil"), Ok("eng+fil"));

    // Oversized image dimensions rejected before OCR.
    let tight_limits = ContentExtractor::new(
        Arc::new(MockOcr {
            response: Ok("should not run".to_string()),
        }),
        Arc::new(MockRasterizer { available: false }),
        ExtractionLimits {
            max_image_width: 32,
            max_image_height: 32,
            ..Default::default()
        },
    );
    let cancel = AtomicBool::new(false);
    let limit_res = tight_limits.extract(ItemKind::Image, &png, "eng", &staging, &cancel);
    assert_eq!(limit_res.status, ItemStatus::Failed);
    assert_eq!(
        limit_res.safe_error_code.as_deref(),
        Some("IMAGE_MALFORMED_OR_OVERSIZED")
    );

    // OCR engine unavailable -> honest failure with safe code.
    let no_ocr = ContentExtractor::new(
        Arc::new(MockOcr {
            response: Err(OcrError::EngineUnavailable),
        }),
        Arc::new(MockRasterizer { available: false }),
        ExtractionLimits::default(),
    );
    let unavail_res = no_ocr.extract(ItemKind::Image, &png, "eng", &staging, &cancel);
    assert_eq!(unavail_res.status, ItemStatus::Failed);
    assert_eq!(
        unavail_res.safe_error_code.as_deref(),
        Some("OCR_ENGINE_UNAVAILABLE")
    );

    // Cooperative cancellation before OCR returns Cancelled cleanly.
    let cancelled_flag = AtomicBool::new(true);
    let cancel_res = no_ocr.extract(ItemKind::Image, &png, "eng", &staging, &cancelled_flag);
    assert_eq!(cancel_res.status, ItemStatus::Cancelled);
}

#[test]
fn synthetic_corpus_classification_accuracy_and_literal_field_provenance() {
    let cases: &[(&str, ItemKind, &str, &str, &str)] = &[
        (
            "English receipt",
            ItemKind::Image,
            "Northstar Receipt",
            "Official Receipt #40821 Laptop warranty Total PHP 42,500.00 Nov 4, 2026",
            "receipts",
        ),
        (
            "Taglish receipt",
            ItemKind::Image,
            "Resibo Groceries",
            "Resibo ng bayad sa tindahan sukli PHP 120.00 subtotal",
            "receipts",
        ),
        (
            "Housing listing",
            ItemKind::Image,
            "Condo Mandaluyong",
            "Studio apartment monthly rent PHP 14,500 security deposit viewing Saturday",
            "housing",
        ),
        (
            "Student study notes",
            ItemKind::Text,
            "CS204 Notes",
            "Study notes on IPv4 subnet CIDR exam reviewer chapter 4",
            "study",
        ),
        (
            "Employee resume",
            ItemKind::Pdf,
            "Alex Resume",
            "Curriculum vitae employment experience operations analyst certificate",
            "documents",
        ),
        (
            "Single ambiguous word stays uncategorized",
            ItemKind::Text,
            "Random Memo",
            "Meeting total attendees was five on 03/04/2026 budget 8000",
            "uncategorized",
        ),
    ];

    let mut matched = 0usize;
    for (label, kind, title, text, expected_cat) in cases {
        let outcome = classify_and_extract(*kind, title, "sample.txt", text);
        assert_eq!(
            outcome.category_id, *expected_cat,
            "corpus case '{label}' misclassified"
        );
        matched += 1;
    }
    assert_eq!(matched, cases.len());

    // Ambiguous date (`03/04/2026`) and bare number (`8000`) must NOT be guessed.
    let ambiguous_fields =
        extract_literal_fields("Meet on 03/04/2026 with budget 8000 and call 0917-555-0199");
    assert!(
        !ambiguous_fields.iter().any(|f| f.field == "explicit_date"),
        "ambiguous numeric date must not be guessed"
    );
    assert!(
        !ambiguous_fields
            .iter()
            .any(|f| f.field == "currency_amount"),
        "bare number without currency must not be guessed"
    );
    assert!(ambiguous_fields
        .iter()
        .any(|f| f.field == "phone" && f.value == "0917-555-0199"));
}

#[tokio::test]
async fn end_to_end_pipeline_persists_fields_fts_and_protects_overrides_on_reprocess() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let inbox = dir.path().join("inbox");
    fs::create_dir_all(&inbox).expect("inbox");

    let png_path = inbox.join("laptop_receipt.png");
    write_synthetic_png(&png_path, 48, 48);

    let service = OrganizerAppService::open_at(lib_root.clone()).expect("open");
    let store = ImportPreviewStore::default();
    let pending = scan_import_preview(
        &service,
        std::slice::from_ref(&png_path),
        Some(&inbox),
        "Selected files".to_string(),
    )
    .expect("scan");
    let preview = store.insert(pending).expect("store");
    let committed =
        commit_import_preview(&service, &store, &preview.preview_id, DuplicatePolicy::Skip)
            .expect("commit");
    let item_id = committed.imported_item_ids[0].clone();

    let extractor = Arc::new(ContentExtractor::new(
        Arc::new(MockOcr {
            response: Ok(
                "Northstar Official Receipt Laptop Warranty Total PHP 42,500.00 Date 2026-11-04 support@northstar.invalid"
                    .to_string(),
            ),
        }),
        Arc::new(MockRasterizer { available: true }),
        ExtractionLimits::default(),
    ));
    let processor = Arc::new(ExtractionPipelineProcessor::new(service.clone(), extractor));
    let coordinator = JobCoordinator::new(
        service.clone(),
        processor,
        Arc::new(NoopProgressSink),
        Some(1),
    );
    coordinator.start(&tokio::runtime::Handle::current());
    coordinator.wake();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(item)) = service.get_item(&item_id) {
            if item.status == ItemStatus::Ready {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let processed = service.get_item(&item_id).expect("get").expect("exists");
    assert_eq!(processed.status, ItemStatus::Ready);
    assert_eq!(processed.extraction_version, EXTRACTION_VERSION);
    assert_eq!(processed.category_id, "receipts");
    assert!(processed.extracted_text.contains("Laptop Warranty"));

    let fields = service
        .list_item_extracted_fields(&item_id)
        .expect("list fields");
    assert!(fields
        .iter()
        .any(|f| f.field == "currency_amount" && f.value == "PHP 42,500.00"));
    assert!(fields
        .iter()
        .any(|f| f.field == "email" && f.value == "support@northstar.invalid"));

    // Verify FTS5 indexed extracted OCR content.
    let db = Database::open(&lib_root.join("library.db")).expect("raw db");
    let hits: i64 = db
        .conn()
        .query_row(
            "SELECT COUNT(1) FROM items_fts WHERE items_fts MATCH 'warranty'",
            [],
            |r| r.get(0),
        )
        .expect("fts5 match");
    assert_eq!(hits, 1);

    // User manually overrides category + title + adds a manual tag, then reprocesses item!
    service
        .update_item_title(&item_id, "WorkBook 14 Proof of Purchase")
        .expect("override title");
    service
        .update_item_category(&item_id, "documents")
        .expect("override category");
    service
        .add_manual_tag(&item_id, "keep-for-claim")
        .expect("add manual tag");

    coordinator
        .reprocess_item(&item_id)
        .expect("enqueue reprocess");
    let deadline2 = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline2 {
        if let Ok(Some(item)) = service.get_item(&item_id) {
            if item.status == ItemStatus::Ready {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    coordinator.shutdown();

    let after_reprocess = service.get_item(&item_id).expect("get").expect("exists");
    assert_eq!(after_reprocess.status, ItemStatus::Ready);
    assert_eq!(
        after_reprocess.display_title,
        "WorkBook 14 Proof of Purchase"
    );
    assert_eq!(
        after_reprocess.category_id, "documents",
        "user category override must survive reprocessing"
    );
    assert!(after_reprocess
        .tags
        .iter()
        .any(|t| t.label == "keep-for-claim" && t.origin == TagOrigin::Manual));
}

#[tokio::test]
async fn batch_reprocess_incomplete_items_updates_partial_images_and_preserves_overrides() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let src_dir = dir.path().join("sources");
    fs::create_dir_all(&src_dir).expect("sources");

    let img_path = src_dir.join("screenshot_001.png");
    write_synthetic_png(&img_path, 48, 32);

    let service = OrganizerAppService::open_at(lib_root).expect("open service");

    // First pass: simulate OCR unavailable so the screenshot ends up as `partial`.
    let preview_store = ImportPreviewStore::default();
    let pending = scan_import_preview(
        &service,
        std::slice::from_ref(&img_path),
        Some(&src_dir),
        "Selected files".to_string(),
    )
    .expect("scan");
    let preview = preview_store.insert(pending).expect("store");
    let commit = commit_import_preview(
        &service,
        &preview_store,
        &preview.preview_id,
        DuplicatePolicy::Skip,
    )
    .expect("commit");
    let item_id = commit.imported_item_ids[0].clone();

    let unavailable_extractor = Arc::new(ContentExtractor::new(
        Arc::new(MockOcr {
            response: Err(OcrError::EngineUnavailable),
        }),
        Arc::new(MockRasterizer { available: false }),
        ExtractionLimits::default(),
    ));
    let coord1 = JobCoordinator::new(
        service.clone(),
        Arc::new(ExtractionPipelineProcessor::new(
            service.clone(),
            unavailable_extractor,
        )),
        Arc::new(NoopProgressSink),
        Some(1),
    );
    coord1.start(&tokio::runtime::Handle::current());
    coord1.wake();

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(item)) = service.get_item(&item_id) {
            if matches!(item.status, ItemStatus::Partial | ItemStatus::Failed) {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    coord1.shutdown();

    let partial_item = service.get_item(&item_id).expect("get").expect("exists");
    assert!(matches!(
        partial_item.status,
        ItemStatus::Partial | ItemStatus::Failed
    ));

    // User sets a manual title override before installing OCR.
    service
        .update_item_title(&item_id, "My Receipt Screenshot")
        .expect("title override");

    // Second pass: OCR is now available; trigger batch `reprocess_incomplete_items`.
    let working_extractor = Arc::new(ContentExtractor::new(
        Arc::new(MockOcr {
            response: Ok("Official Receipt Total PHP 990.00".to_string()),
        }),
        Arc::new(MockRasterizer { available: false }),
        ExtractionLimits::default(),
    ));
    let coord2 = JobCoordinator::new(
        service.clone(),
        Arc::new(ExtractionPipelineProcessor::new(
            service.clone(),
            working_extractor,
        )),
        Arc::new(NoopProgressSink),
        Some(1),
    );
    coord2.start(&tokio::runtime::Handle::current());

    let batch = coord2
        .reprocess_incomplete_items()
        .expect("reprocess incomplete")
        .expect("should enqueue 1 partial item");
    assert_eq!(batch.total_count, 1);

    let deadline2 = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline2 {
        if let Ok(Some(item)) = service.get_item(&item_id) {
            if item.status == ItemStatus::Ready {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    coord2.shutdown();

    let ready_item = service.get_item(&item_id).expect("get").expect("exists");
    assert_eq!(ready_item.status, ItemStatus::Ready);
    assert_eq!(ready_item.display_title, "My Receipt Screenshot");
    assert_eq!(ready_item.category_id, "receipts");
    assert!(ready_item.extracted_text.contains("Official Receipt"));

    // Calling again when nothing is partial/failed returns None cleanly.
    assert!(service
        .enqueue_reprocess_incomplete_items()
        .expect("no incomplete")
        .is_none());

    // Calling install_local_tesseract when OCR is already available returns immediately with zero external call.
    let working_ocr = MockOcr {
        response: Ok("ready".to_string()),
    };
    let install_res = install_local_tesseract(&working_ocr);
    assert!(install_res.installed);
    assert!(install_res.already_installed);
    assert!(install_res.availability.engine_available);
}
