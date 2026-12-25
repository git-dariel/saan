use std::fs;

use rusqlite::params;
use saan_lib::application::service::OrganizerAppService;
use saan_lib::domain::error::{redact_diagnostic_message, AppError, ErrorCode};
use saan_lib::domain::models::{
    CreateInlineItemRequest, ItemKind, ItemStatus, OcrLanguagePreference, SystemExtractionUpdate,
    TagOrigin, ThemePreference, UpdateSettingsRequest,
};
use saan_lib::domain::validation::validate_managed_relpath;
use saan_lib::infrastructure::db::Database;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[test]
fn fresh_and_reopened_db_migrations_fts5_and_foreign_keys() {
    let dir = TempDir::new().expect("temp dir");
    let root = dir.path().join("lib");

    {
        let service = OrganizerAppService::open_at(root.clone()).expect("open fresh service");
        let summary = service.get_storage_summary().expect("storage summary");
        assert!(summary.fts5_available, "bundled SQLite must enable FTS5");
        assert_eq!(summary.schema_version, 2);
        assert_eq!(summary.item_count, 0);

        let categories = service.list_categories().expect("categories");
        assert_eq!(categories.len(), 7);
        assert!(categories.iter().any(|c| c.id == "uncategorized"));
    }

    // Reopen existing migrated DB and verify idempotency and FK enforcement.
    {
        let db = Database::open(&root.join("library.db")).expect("reopen migrated db");
        assert_eq!(db.schema_version().expect("schema version"), 2);
        let fk_enabled: i64 = db
            .conn()
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("pragma foreign_keys");
        assert_eq!(fk_enabled, 1, "PRAGMA foreign_keys must be enabled");

        let fk_err = db.conn().execute(
            "INSERT INTO items (
                id, display_title, original_name, kind, mime_type, size_bytes,
                imported_at, category_id, status
             ) VALUES (
                'bad-fk', 'Test', 'test.txt', 'text', 'text/plain', 4,
                '2026-12-26T00:00:00Z', 'nonexistent_cat', 'ready'
             )",
            [],
        );
        assert!(
            fk_err.is_err(),
            "foreign key constraint must reject unknown category"
        );
    }
}

#[test]
fn persisted_records_settings_and_fts_survive_restart() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let source_dir = dir.path().join("user_sources");
    fs::create_dir_all(&source_dir).expect("source dir");

    let source_file = source_dir.join("receipt_sample.txt");
    let source_bytes = b"Synthetic receipt: WorkBook 14 Laptop Total PHP 42500";
    fs::write(&source_file, source_bytes).expect("write source");
    let original_hash = sha256_bytes(source_bytes);

    let note_id: String;
    let file_item_id: String;

    // Session 1: write data and close.
    {
        let service = OrganizerAppService::open_at(lib_root.clone()).expect("open session 1");
        let note = service
            .create_inline_item(CreateInlineItemRequest {
                kind: ItemKind::Note,
                title: Some("Subnet quick sheet".to_string()),
                content: "IPv4 /24 has 254 usable host addresses".to_string(),
            })
            .expect("create note");
        note_id = note.id.clone();

        let imported = service
            .import_managed_file(
                &source_file,
                Some(&source_dir),
                ItemKind::Text,
                "text/plain",
                Some("Synthetic folder".to_string()),
            )
            .expect("import file");
        file_item_id = imported.id.clone();
        assert_eq!(imported.sha256.as_deref(), Some(original_hash.as_str()));
        assert!(imported
            .managed_relpath
            .as_deref()
            .unwrap()
            .starts_with("files/"));
        assert!(
            !imported
                .managed_relpath
                .as_deref()
                .unwrap()
                .contains("receipt_sample"),
            "managed path must use UUID, not original filename"
        );

        service
            .update_settings(UpdateSettingsRequest {
                theme: Some(ThemePreference::Dark),
                ocr_language: Some(OcrLanguagePreference::EngFil),
                max_import_file_mb: Some(25),
                onboarding_completed: Some(true),
                ..Default::default()
            })
            .expect("save settings");
    }

    // Session 2: reopen after simulated restart and verify persistence.
    {
        let service = OrganizerAppService::open_at(lib_root.clone()).expect("open session 2");
        let items = service.list_items(None).expect("list items after restart");
        assert_eq!(items.len(), 2);

        let summary = service.get_storage_summary().expect("storage summary");
        assert_eq!(summary.item_count, 2);
        assert_eq!(summary.category_counts.get("notes"), Some(&1));
        assert_eq!(summary.category_counts.get("uncategorized"), Some(&1));

        let loaded_note = service
            .get_item(&note_id)
            .expect("get note")
            .expect("note exists");
        assert_eq!(loaded_note.display_title, "Subnet quick sheet");
        assert_eq!(
            loaded_note.extracted_text,
            "IPv4 /24 has 254 usable host addresses"
        );

        let loaded_file = service
            .get_item(&file_item_id)
            .expect("get file item")
            .expect("file item exists");
        let managed_path = service
            .storage()
            .resolve_managed_path(loaded_file.managed_relpath.as_deref().unwrap())
            .expect("managed file exists after restart");
        assert_eq!(fs::read(&managed_path).expect("read managed"), source_bytes);

        let settings = service.get_settings().expect("get settings after restart");
        assert_eq!(settings.theme, ThemePreference::Dark);
        assert_eq!(settings.ocr_language, OcrLanguagePreference::EngFil);
        assert_eq!(settings.max_import_file_mb, 25);
        assert!(settings.onboarding_completed);

        // Verify FTS5 index queryable after restart and rebuildable.
        let rebuilt = service.rebuild_fts_index().expect("rebuild fts");
        assert_eq!(rebuilt, 2);

        let db = Database::open(&lib_root.join("library.db")).expect("open raw db");
        let fts_hits: i64 = db
            .conn()
            .query_row(
                "SELECT COUNT(1) FROM items_fts WHERE items_fts MATCH 'usable'",
                [],
                |row| row.get(0),
            )
            .expect("fts5 match query");
        assert_eq!(fts_hits, 1);

        // Remove managed item and verify original source file is completely untouched!
        service
            .remove_item(&file_item_id)
            .expect("remove managed item");
        assert!(
            !managed_path.exists(),
            "managed copy must be deleted on remove"
        );
        assert!(
            source_file.exists(),
            "original source file must remain untouched"
        );
        assert_eq!(
            sha256_bytes(&fs::read(&source_file).expect("read source")),
            original_hash,
            "original source bytes/hash must remain unchanged"
        );
    }
}

#[test]
fn duplicate_detection_cleans_up_staged_copy_and_preserves_original() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("library");
    let source_dir = dir.path().join("sources");
    fs::create_dir_all(&source_dir).expect("source dir");

    let file_a = source_dir.join("doc_a.txt");
    let file_b = source_dir.join("doc_b_identical.txt");
    fs::write(&file_a, b"identical synthetic bytes 12345").expect("write a");
    fs::write(&file_b, b"identical synthetic bytes 12345").expect("write b");

    let service = OrganizerAppService::open_at(lib_root).expect("open service");
    let first = service
        .import_managed_file(
            &file_a,
            Some(&source_dir),
            ItemKind::Text,
            "text/plain",
            None,
        )
        .expect("first import");

    let dup_err = service
        .import_managed_file(
            &file_b,
            Some(&source_dir),
            ItemKind::Text,
            "text/plain",
            None,
        )
        .expect_err("duplicate must be rejected");

    match dup_err {
        AppError::DuplicateFile { existing_item_id } => {
            assert_eq!(existing_item_id, first.id);
        }
        other => panic!("expected DuplicateFile error, got {other:?}"),
    }

    // Recovery should find zero leftover staging files and zero orphan managed files.
    let report = service.run_startup_recovery().expect("recovery");
    assert_eq!(report.staging_files_cleaned, 0);
    assert_eq!(report.orphan_managed_files_removed, 0);
    assert!(
        file_b.exists(),
        "duplicate source file must never be deleted"
    );
}

#[test]
fn user_overrides_and_manual_tags_survive_system_reprocessing() {
    let dir = TempDir::new().expect("temp dir");
    let service = OrganizerAppService::open_at(dir.path().join("lib")).expect("open");

    let item = service
        .create_inline_item(CreateInlineItemRequest {
            kind: ItemKind::Note,
            title: Some("Initial note".to_string()),
            content: "Receipt total 1500".to_string(),
        })
        .expect("create");

    service
        .update_item_title(&item.id, "My Custom Warranty Note")
        .expect("override title");
    service
        .update_item_category(&item.id, "documents")
        .expect("override category");
    service
        .add_manual_tag(&item.id, "Important-2026")
        .expect("add manual tag");

    let updated = service
        .apply_system_extraction(SystemExtractionUpdate {
            item_id: item.id.clone(),
            suggested_title: Some("Auto-Generated Receipt Title".to_string()),
            suggested_category_id: Some("receipts".to_string()),
            extracted_text: "Updated extracted text with warranty details".to_string(),
            status: ItemStatus::Ready,
            status_note: None,
            diagnostic_code: None,
            extraction_version: 2,
            rule_tags: vec!["receipt".to_string(), "warranty".to_string()],
        })
        .expect("apply system extraction");

    assert_eq!(updated.display_title, "My Custom Warranty Note");
    assert!(updated.title_overridden);
    assert_eq!(updated.category_id, "documents");
    assert!(updated.category_overridden);
    assert_eq!(
        updated.extracted_text,
        "Updated extracted text with warranty details"
    );
    assert_eq!(updated.extraction_version, 2);
    assert!(updated
        .tags
        .iter()
        .any(|t| t.label == "Important-2026" && t.origin == TagOrigin::Manual));
    assert!(updated
        .tags
        .iter()
        .any(|t| t.label == "warranty" && t.origin == TagOrigin::Rule));
}

#[test]
fn startup_recovery_cleans_staging_orphans_and_interrupted_jobs() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("lib");
    let source_dir = dir.path().join("src");
    fs::create_dir_all(&source_dir).expect("src dir");

    let valid_src = source_dir.join("keep.txt");
    fs::write(&valid_src, b"keep this managed file").expect("write keep");

    let service = OrganizerAppService::open_at(lib_root.clone()).expect("open");
    let kept = service
        .import_managed_file(
            &valid_src,
            Some(&source_dir),
            ItemKind::Text,
            "text/plain",
            None,
        )
        .expect("import valid");

    // Simulate crash artifacts: temp file in staging, orphan file in files/, stuck processing job.
    let stale_tmp = service.storage().staging_dir().join("aborted.tmp");
    fs::write(&stale_tmp, b"partial").expect("write stale tmp");

    let orphan_dir = service.storage().files_dir().join("zz");
    fs::create_dir_all(&orphan_dir).expect("orphan shard");
    let orphan_file = orphan_dir.join("orphan-uuid.txt");
    fs::write(&orphan_file, b"orphan").expect("write orphan");

    {
        let db = Database::open(&lib_root.join("library.db")).expect("raw db");
        db.conn()
            .execute(
                "INSERT INTO jobs (
                    id, item_id, job_type, state, attempts, created_at, updated_at
                 ) VALUES (
                    'job-1', ?1, 'extract', 'processing', 1,
                    '2026-12-26T00:00:00Z', '2026-12-26T00:00:00Z'
                 )",
                params![kept.id],
            )
            .expect("insert stuck job");
    }

    let report = service.run_startup_recovery().expect("run recovery");
    assert_eq!(report.staging_files_cleaned, 1);
    assert_eq!(report.orphan_managed_files_removed, 1);
    assert_eq!(report.interrupted_jobs_reset, 1);
    assert!(!stale_tmp.exists());
    assert!(!orphan_file.exists());
    assert!(service
        .storage()
        .resolve_managed_path(kept.managed_relpath.as_deref().unwrap())
        .is_ok());
}

#[test]
fn security_path_limits_and_diagnostic_redaction() {
    let dir = TempDir::new().expect("temp dir");
    let lib_root = dir.path().join("lib");
    let allowed_dir = dir.path().join("allowed");
    let outside_dir = dir.path().join("outside");
    fs::create_dir_all(&allowed_dir).expect("allowed");
    fs::create_dir_all(&outside_dir).expect("outside");

    let outside_file = outside_dir.join("secret.txt");
    fs::write(&outside_file, b"outside root").expect("write outside");

    let big_file = allowed_dir.join("too_big.txt");
    fs::write(&big_file, vec![b'a'; 2048]).expect("write big");

    let service = OrganizerAppService::open_at(lib_root).expect("open");

    // Reject path escaping allowed_root.
    let escape_err = service
        .storage()
        .stage_and_commit_file(&outside_file, Some(&allowed_dir), 1024 * 1024)
        .expect_err("escape must fail");
    assert_eq!(escape_err.code(), ErrorCode::PathSecurity);

    // Reject oversized file and ensure staging cleaned up.
    let limit_err = service
        .storage()
        .stage_and_commit_file(&big_file, Some(&allowed_dir), 1024)
        .expect_err("oversized must fail");
    assert_eq!(limit_err.code(), ErrorCode::LimitExceeded);
    assert_eq!(
        fs::read_dir(service.storage().staging_dir())
            .expect("read staging")
            .count(),
        0,
        "failed staging must leave no temp files"
    );

    // Reject hostile managed relative paths.
    for hostile in [
        "",
        "../library.db",
        "files/../library.db",
        "files/aa/../../escape.txt",
        "C:\\Windows\\win.ini",
        "/etc/passwd",
        "files/aa/bad\0name.txt",
        "files\\aa\\backslashes.txt",
    ] {
        assert!(
            validate_managed_relpath(hostile).is_err(),
            "hostile relpath should fail: {hostile}"
        );
        assert!(service.storage().remove_managed_file(hostile).is_err());
    }

    // Diagnostic redaction strips host paths and never leaks raw IO/DB details.
    let redacted =
        redact_diagnostic_message("Failed reading C:\\Users\\Alice\\Private\\tax.pdf right now");
    assert!(!redacted.contains("Alice"));
    assert!(!redacted.contains("tax.pdf"));
    assert!(redacted.contains("[redacted-path]"));

    let io_safe = AppError::StorageIo(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "C:\\Users\\Alice\\Secret\\doc.pdf access denied",
    ))
    .to_safe_response();
    assert_eq!(io_safe.code, ErrorCode::StorageIo);
    assert!(!io_safe.message.contains("Alice"));
    assert!(!io_safe.message.contains("Secret"));
}
