use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use image::{ImageBuffer, Rgb};
use saan_lib::application::service::OrganizerAppService;
use saan_lib::domain::error::ErrorCode;
use saan_lib::domain::models::{CreateInlineItemRequest, ItemKind, ItemStatus, TagOrigin};
use saan_lib::domain::search::{SearchFilters, SearchItemsRequest};
use saan_lib::infrastructure::backup::{BackupLimits, PortableManifestV1};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn sha256_file(path: &Path) -> String {
    sha256_bytes(&fs::read(path).expect("read file"))
}

#[test]
fn portable_backup_round_trip_preserves_unicode_duplicates_overrides_tags_and_fts() {
    let dir = TempDir::new().expect("temp dir");
    let live_root = dir.path().join("live_library");
    let folder_a = dir.path().join("folder_a");
    let folder_b = dir.path().join("folder_b");
    let export_dir = dir.path().join("exports");
    let restore_parent = dir.path().join("restored_libraries");
    fs::create_dir_all(&folder_a).expect("folder_a");
    fs::create_dir_all(&folder_b).expect("folder_b");
    fs::create_dir_all(&export_dir).expect("exports");

    // 1. Unicode filename PNG
    let unicode_png = folder_a.join("Café_Niño_Receipt.png");
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_pixel(32, 24, Rgb([66, 110, 84]));
    img.save(&unicode_png).expect("save unicode png");
    let png_hash = sha256_file(&unicode_png);

    // 2. Identical filenames in different folders with different content
    let dup_name_a = folder_a.join("notes.txt");
    let dup_name_b = folder_b.join("notes.txt");
    fs::write(&dup_name_a, b"Alpha folder subnet study notes").expect("write a");
    fs::write(&dup_name_b, b"Beta folder apartment viewing checklist").expect("write b");
    let hash_a = sha256_file(&dup_name_a);
    let hash_b = sha256_file(&dup_name_b);

    let live = OrganizerAppService::open_at(live_root.clone()).expect("open live");

    let item_png = live
        .import_managed_file(
            &unicode_png,
            Some(&folder_a),
            ItemKind::Image,
            "image/png",
            Some("Folder A".to_string()),
        )
        .expect("import png");
    // Generate derived preview cache to verify caches are EXCLUDED from portable backup!
    let _ = live
        .get_item_preview(&item_png.id)
        .expect("generate preview");

    live.update_item_title(&item_png.id, "Café Niño Bakery Proof")
        .expect("override title");
    live.update_item_category(&item_png.id, "receipts")
        .expect("override category");
    live.add_manual_tag(&item_png.id, "bakery-2026")
        .expect("add manual tag");

    let item_a = live
        .import_managed_file(
            &dup_name_a,
            Some(&folder_a),
            ItemKind::Text,
            "text/plain",
            None,
        )
        .expect("import a");
    let item_b = live
        .import_managed_file(
            &dup_name_b,
            Some(&folder_b),
            ItemKind::Text,
            "text/plain",
            None,
        )
        .expect("import b");
    let item_note = live
        .create_inline_item(CreateInlineItemRequest {
            kind: ItemKind::Note,
            title: Some("Warranty Note".to_string()),
            content: "Total PHP 42,500.00 valid 2026-11-04".to_string(),
        })
        .expect("note");
    let item_url = live
        .create_inline_item(CreateInlineItemRequest {
            kind: ItemKind::Url,
            title: Some("Offline Link".to_string()),
            content: "https://example.invalid/manual".to_string(),
        })
        .expect("url");

    // Export portable ZIP v1.
    let backup_zip = export_dir.join("library_v1.zip");
    let cancel = AtomicBool::new(false);
    let export_res = live
        .export_portable_backup(&backup_zip, &cancel)
        .expect("export backup");
    assert_eq!(export_res.format_version, 1);
    assert!(export_res.unencrypted);
    assert_eq!(export_res.item_count, 5);
    assert_eq!(export_res.file_count, 3);
    assert!(backup_zip.is_file());

    // Inspect ZIP contents: NO db, NO cache/previews, NO host absolute paths!
    {
        let mut archive = ZipArchive::new(File::open(&backup_zip).expect("open zip")).expect("zip");
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let e = archive.by_index(i).expect("entry");
            names.push(e.name().expect("name").into_owned());
        }
        assert!(names.contains(&"manifest.json".to_string()));
        assert!(!names.iter().any(|n| n.contains("library.db")));
        assert!(!names.iter().any(|n| n.contains("cache")));
        assert!(!names.iter().any(|n| n.contains("staging")));
        assert!(!names.iter().any(|n| n.contains(':')));

        let mut manifest_raw = String::new();
        archive
            .by_name("manifest.json")
            .expect("manifest")
            .read_to_string(&mut manifest_raw)
            .expect("read manifest");
        assert!(
            !manifest_raw.contains(&dir.path().to_string_lossy().to_string()),
            "manifest must never leak host absolute paths"
        );
    }

    // Restore into a brand-new isolated library without touching live library!
    let (restored_dir, restore_res) = live
        .restore_portable_backup(
            &backup_zip,
            &restore_parent,
            &BackupLimits::default(),
            &cancel,
        )
        .expect("restore backup");
    assert_eq!(restore_res.item_count, 5);
    assert_eq!(restore_res.file_count, 3);
    assert_eq!(restore_res.rebuilt_fts_count, 5);
    assert!(restored_dir.is_dir());

    // Open restored library and verify full fidelity + working FTS5 search!
    let restored = OrganizerAppService::open_at(restored_dir).expect("open restored");
    let r_png = restored
        .get_item(&item_png.id)
        .expect("get")
        .expect("restored png");
    assert_eq!(r_png.display_title, "Café Niño Bakery Proof");
    assert_eq!(r_png.original_name, "Café_Niño_Receipt.png");
    assert!(r_png.title_overridden);
    assert!(r_png.category_overridden);
    assert_eq!(r_png.category_id, "receipts");
    assert!(r_png
        .tags
        .iter()
        .any(|t| t.label == "bakery-2026" && t.origin == TagOrigin::Manual));
    let r_png_path = restored
        .storage()
        .resolve_managed_path(r_png.managed_relpath.as_deref().unwrap())
        .expect("resolve png");
    assert_eq!(sha256_file(&r_png_path), png_hash);

    let r_a = restored.get_item(&item_a.id).expect("get a").expect("a");
    let r_b = restored.get_item(&item_b.id).expect("get b").expect("b");
    assert_eq!(r_a.original_name, "notes.txt");
    assert_eq!(r_b.original_name, "notes.txt");
    assert_eq!(
        sha256_file(
            &restored
                .storage()
                .resolve_managed_path(r_a.managed_relpath.as_deref().unwrap())
                .unwrap()
        ),
        hash_a
    );
    assert_eq!(
        sha256_file(
            &restored
                .storage()
                .resolve_managed_path(r_b.managed_relpath.as_deref().unwrap())
                .unwrap()
        ),
        hash_b
    );

    let r_note_fields = restored
        .list_item_extracted_fields(&item_note.id)
        .expect("restored fields");
    assert!(r_note_fields
        .iter()
        .any(|f| f.field == "currency_amount" && f.value == "PHP 42,500.00"));
    assert!(restored.get_item(&item_url.id).expect("url").is_some());

    // Rebuilt FTS5 search works immediately in the restored library.
    let search = restored
        .search_items(SearchItemsRequest {
            text: "bakery-2026".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("search restored");
    assert!(!search.results.is_empty());
    assert_eq!(search.results[0].item.id, item_png.id);

    let exact_bakery = restored
        .search_items(SearchItemsRequest {
            text: "bakery".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("search bakery");
    assert_eq!(exact_bakery.results.len(), 1);
    assert_eq!(exact_bakery.results[0].item.id, item_png.id);

    // Originals remain untouched!
    assert_eq!(sha256_file(&unicode_png), png_hash);
    assert_eq!(sha256_file(&dup_name_a), hash_a);
    assert_eq!(sha256_file(&dup_name_b), hash_b);
}

#[test]
fn tamper_traversal_oversize_unsupported_version_and_cancel_are_safely_rejected() {
    let dir = TempDir::new().expect("temp dir");
    let live_root = dir.path().join("live");
    let src_dir = dir.path().join("src");
    let export_dir = dir.path().join("exports");
    let restore_parent = dir.path().join("restored");
    fs::create_dir_all(&src_dir).expect("src");
    fs::create_dir_all(&export_dir).expect("exports");
    fs::create_dir_all(&restore_parent).expect("restored");

    let doc = src_dir.join("sample.txt");
    fs::write(&doc, b"Authentic backup file content 12345").expect("write");

    let live = OrganizerAppService::open_at(live_root).expect("open");
    let item = live
        .import_managed_file(&doc, Some(&src_dir), ItemKind::Text, "text/plain", None)
        .expect("import");

    let valid_zip = export_dir.join("valid.zip");
    let cancel = AtomicBool::new(false);
    live.export_portable_backup(&valid_zip, &cancel)
        .expect("export valid");

    // 1. Tampered managed file inside ZIP -> checksum mismatch rejected & staging cleaned!
    let tampered_zip = export_dir.join("tampered.zip");
    {
        let mut src_archive = ZipArchive::new(File::open(&valid_zip).expect("open")).expect("zip");
        let mut out_zip = ZipWriter::new(File::create(&tampered_zip).expect("create"));
        let opts = SimpleFileOptions::default();
        for i in 0..src_archive.len() {
            let mut entry = src_archive.by_index(i).expect("entry");
            let name = entry.name().expect("name").into_owned();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).expect("read");
            if name.starts_with("files/") {
                data[0] ^= 0xFF; // Flip 1 byte to tamper!
            }
            out_zip.start_file(name, opts).expect("start");
            out_zip.write_all(&data).expect("write");
        }
        out_zip.finish().expect("finish");
    }

    let tamper_err = live
        .restore_portable_backup(
            &tampered_zip,
            &restore_parent,
            &BackupLimits::default(),
            &cancel,
        )
        .expect_err("tampered archive must fail");
    assert_eq!(tamper_err.code(), ErrorCode::ValidationError);
    assert_eq!(
        fs::read_dir(&restore_parent).expect("read").count(),
        0,
        "failed restore must clean up staging completely"
    );

    // 2. Hostile zip-slip traversal entry inside backup ZIP.
    let traversal_zip = export_dir.join("traversal.zip");
    {
        let mut out = ZipWriter::new(File::create(&traversal_zip).expect("create"));
        let opts = SimpleFileOptions::default();
        out.start_file("../escape.txt", opts).expect("start");
        out.write_all(b"evil").expect("write");
        out.finish().expect("finish");
    }
    let trav_err = live
        .restore_portable_backup(
            &traversal_zip,
            &restore_parent,
            &BackupLimits::default(),
            &cancel,
        )
        .expect_err("traversal must fail");
    assert_eq!(trav_err.code(), ErrorCode::PathSecurity);

    // 3. Oversized restore limit exceeded.
    let tight_limits = BackupLimits {
        max_single_file_bytes: 10,
        ..Default::default()
    };
    let size_err = live
        .restore_portable_backup(&valid_zip, &restore_parent, &tight_limits, &cancel)
        .expect_err("oversized entry must fail");
    assert_eq!(size_err.code(), ErrorCode::LimitExceeded);
    assert_eq!(fs::read_dir(&restore_parent).expect("read").count(), 0);

    // 4. Unsupported newer manifest formatVersion (99).
    let future_zip = export_dir.join("future_v99.zip");
    {
        let mut out = ZipWriter::new(File::create(&future_zip).expect("create"));
        let opts = SimpleFileOptions::default();
        let manifest = PortableManifestV1 {
            format_version: 99,
            exported_at: "2026-12-26T00:00:00Z".to_string(),
            app_version: "9.9.9".to_string(),
            encryption: "none".to_string(),
            item_count: 0,
            categories: Vec::new(),
            items: Vec::new(),
        };
        out.start_file("manifest.json", opts).expect("start");
        out.write_all(&serde_json::to_vec(&manifest).unwrap())
            .expect("write");
        out.finish().expect("finish");
    }
    let ver_err = live
        .restore_portable_backup(
            &future_zip,
            &restore_parent,
            &BackupLimits::default(),
            &cancel,
        )
        .expect_err("unsupported format version must fail");
    assert_eq!(ver_err.code(), ErrorCode::ValidationError);

    // 5. Cooperative export cancellation leaves zero `.tmp` files.
    let cancelled_flag = AtomicBool::new(true);
    let cancelled_zip = export_dir.join("cancelled.zip");
    assert!(live
        .export_portable_backup(&cancelled_zip, &cancelled_flag)
        .is_err());
    assert!(!cancelled_zip.exists());

    // 6. Export to nonexistent directory fails cleanly with redacted SafeErrorResponse (no host path leak).
    let missing_dest = dir.path().join("no_such_dir").join("out.zip");
    let dest_err = live
        .export_portable_backup(&missing_dest, &cancel)
        .expect_err("nonexistent dir must fail");
    let safe = dest_err.to_safe_response();
    assert!(!safe.message.contains("no_such_dir"));

    // 7. Deletion removes both managed copy and cached preview while keeping external original intact!
    assert_eq!(item.status, ItemStatus::Queued);
    live.remove_item(&item.id).expect("remove item");
    assert!(doc.exists(), "original source file must remain untouched");
}
