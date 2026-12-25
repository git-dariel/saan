use std::time::Instant;

use saan_lib::application::service::OrganizerAppService;
use saan_lib::domain::models::{CreateInlineItemRequest, ItemKind, ItemStatus, NewManagedFileItem};
use saan_lib::domain::search::{DateRangeFilter, SearchFilters, SearchItemsRequest};
use tempfile::TempDir;

fn seed_relevance_corpus(service: &OrganizerAppService) -> Vec<(String, &'static str)> {
    let entries: &[(&'static str, ItemKind, &'static str, &'static str)] = &[
        (
            "receipt_laptop",
            ItemKind::Note,
            "Northstar Laptop Warranty Receipt",
            "Official Receipt #NS-40821. WorkBook 14 Laptop. Total PHP 42,500.00. Standard 2-year laptop warranty valid through Nov 2028.",
        ),
        (
            "study_subnet",
            ItemKind::Note,
            "CS204 Networking Subnet Study Notes",
            "IPv4 networking subnet quick sheet: /24 provides 254 usable host addresses, /26 splits into 4 subnets of 62 hosts each. CIDR exam reviewer.",
        ),
        (
            "resume_alex",
            ItemKind::Note,
            "Alex Rivera Resume 2026",
            "Curriculum vitae for Alex Rivera. Operations analyst employment experience in spreadsheet automation and vendor onboarding.",
        ),
        (
            "housing_mandaluyong",
            ItemKind::Note,
            "Studio Apartment Mandaluyong Listing",
            "Studio apartment Mandaluyong near Greenfield. Monthly rent PHP 14,500.00, 1 month advance, 2 months security deposit. Viewing Saturday.",
        ),
        (
            "unicode_cafe",
            ItemKind::Note,
            "Café Niño Bakery Receipt",
            "Official receipt from Café Niño Artisan Bakery. Sourdough loaf and espresso. Total PHP 480.00.",
        ),
        (
            "url_library",
            ItemKind::Url,
            "City Public Library Renewal Guide",
            "https://example.invalid/city-library/renewal — Renew borrowed books online before due date.",
        ),
        (
            "no_amount_memo",
            ItemKind::Note,
            "Apartment Viewing Reminder",
            "Remember to check water pressure and internet fiber lines when visiting apartments.",
        ),
    ];

    let mut ids = Vec::new();
    for (tag, kind, title, content) in entries {
        let item = service
            .create_inline_item(CreateInlineItemRequest {
                kind: *kind,
                title: Some((*title).to_string()),
                content: (*content).to_string(),
            })
            .expect("seed item");
        ids.push((item.id, *tag));
    }

    // Add a failed/encrypted PDF item with filename only (zero extracted text).
    let batch_id = "seed-batch-1";
    service.create_import_batch(batch_id, 1).expect("batch");
    let failed_pdf_id = "failed-pdf-001".to_string();
    service
        .insert_managed_file_with_job(
            &NewManagedFileItem {
                id: failed_pdf_id.clone(),
                display_title: "Encrypted Bank Statement Sample".to_string(),
                original_name: "Encrypted_Bank_Statement_2026.pdf".to_string(),
                kind: ItemKind::Pdf,
                mime_type: "application/pdf".to_string(),
                managed_relpath: "files/00/00000000-0000-0000-0000-000000000001.pdf".to_string(),
                size_bytes: 1024,
                sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                    .to_string(),
                source_label: Some("Synthetic corpus".to_string()),
                original_modified_at: None,
                category_id: "uncategorized".to_string(),
                status: ItemStatus::Failed,
            },
            batch_id,
            "seed-job-1",
        )
        .expect("insert failed pdf");
    ids.push((failed_pdf_id, "failed_pdf"));

    ids
}

fn id_for<'a>(seeded: &'a [(String, &'static str)], key: &str) -> &'a str {
    seeded
        .iter()
        .find(|(_, k)| *k == key)
        .map(|(id, _)| id.as_str())
        .expect("seeded key")
}

#[test]
fn synthetic_corpus_relevance_synonyms_typos_unicode_filters_and_amounts() {
    let dir = TempDir::new().expect("temp dir");
    let service = OrganizerAppService::open_at(dir.path().join("lib")).expect("open");
    let seeded = seed_relevance_corpus(&service);

    // Core relevance suite: verify >= 90% (all 10/10) appear in top 5.
    let relevance_cases: &[(&str, &str, &str)] = &[
        ("exact phrase", "\"laptop warranty\"", "receipt_laptop"),
        ("student subnet", "networking subnet", "study_subnet"),
        ("employee resume", "resume", "resume_alex"),
        (
            "housing query",
            "apartment Mandaluyong",
            "housing_mandaluyong",
        ),
        ("Taglish synonym resibo", "resibo laptop", "receipt_laptop"),
        (
            "Taglish synonym upa",
            "upa mandaluyong",
            "housing_mandaluyong",
        ),
        ("CV synonym", "cv operations", "resume_alex"),
        ("typo tolerance", "netwroking subent", "study_subnet"),
        ("Unicode diacritic folding", "cafe nino", "unicode_cafe"),
        (
            "failed PDF filename match",
            "Encrypted_Bank_Statement_2026",
            "failed_pdf",
        ),
    ];

    let mut top5_hits = 0usize;
    for (label, query, expected_key) in relevance_cases {
        let resp = service
            .search_items(SearchItemsRequest {
                text: (*query).to_string(),
                filters: SearchFilters::default(),
                limit: Some(10),
                offset: Some(0),
            })
            .expect("search");
        let expected_id = id_for(&seeded, expected_key);
        let pos = resp
            .results
            .iter()
            .take(5)
            .position(|r| r.item.id == expected_id);
        assert!(
            pos.is_some(),
            "case '{label}' (query='{query}') missed top-5! Got: {:?}",
            resp.results
                .iter()
                .map(|r| &r.item.display_title)
                .collect::<Vec<_>>()
        );
        top5_hits += 1;
    }
    assert_eq!(top5_hits, relevance_cases.len());

    // Structured kind + category filter.
    let filtered = service
        .search_items(SearchItemsRequest {
            text: "library".to_string(),
            filters: SearchFilters {
                kind: Some(ItemKind::Url),
                category_id: Some("links".to_string()),
                date_range: Some(DateRangeFilter::All),
                max_amount: None,
                min_amount: None,
            },
            limit: Some(10),
            offset: Some(0),
        })
        .expect("filtered search");
    assert_eq!(filtered.results.len(), 1);
    assert_eq!(filtered.results[0].item.id, id_for(&seeded, "url_library"));

    // Explicit numeric amount filter ("below 15000") must match PHP 14,500.00,
    // exclude PHP 42,500.00, AND must NEVER treat unknown numeric metadata as 0!
    let amount_resp = service
        .search_items(SearchItemsRequest {
            text: "apartment below 15000".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("amount search");
    assert_eq!(amount_resp.results.len(), 1);
    assert_eq!(
        amount_resp.results[0].item.id,
        id_for(&seeded, "housing_mandaluyong")
    );
    assert!(
        !amount_resp
            .results
            .iter()
            .any(|r| r.item.id == id_for(&seeded, "no_amount_memo")),
        "items without extracted numeric amount must not be treated as zero"
    );

    // Subjective word "cheap" must return guidance rather than inventing a numeric threshold.
    let cheap_resp = service
        .search_items(SearchItemsRequest {
            text: "cheap apartment".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("cheap search");
    assert!(
        cheap_resp
            .guidance
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .contains("amount"),
        "subjective 'cheap' query should include explicit amount guidance"
    );

    // Empty query returns recent items cleanly with pagination support.
    let empty_page1 = service
        .search_items(SearchItemsRequest {
            text: "   ".to_string(),
            filters: SearchFilters::default(),
            limit: Some(3),
            offset: Some(0),
        })
        .expect("empty page 1");
    assert_eq!(empty_page1.results.len(), 3);
    assert!(empty_page1.has_more);
    assert_eq!(empty_page1.total_count, seeded.len() as u64);

    // Deterministic repeated ordering.
    let run_a = service
        .search_items(SearchItemsRequest {
            text: "receipt".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("run a");
    let run_b = service
        .search_items(SearchItemsRequest {
            text: "receipt".to_string(),
            filters: SearchFilters::default(),
            limit: Some(10),
            offset: Some(0),
        })
        .expect("run b");
    let ids_a: Vec<&str> = run_a.results.iter().map(|r| r.item.id.as_str()).collect();
    let ids_b: Vec<&str> = run_b.results.iter().map(|r| r.item.id.as_str()).collect();
    assert_eq!(ids_a, ids_b, "search ordering must be deterministic");
}

#[test]
fn hostile_queries_sql_and_fts5_injection_never_crash_or_leak() {
    let dir = TempDir::new().expect("temp dir");
    let service = OrganizerAppService::open_at(dir.path().join("lib")).expect("open");
    let _ = seed_relevance_corpus(&service);

    let hostile_queries = [
        "' OR 1=1 --; DROP TABLE items;",
        "\"unclosed quote AND OR NOT NEAR/5 ((()))",
        "*** ::: ^^^ ~~~",
        "title:secret OR item_id:1",
        "null\0byte\0attack",
        &"verylongtoken ".repeat(400),
    ];

    for q in hostile_queries {
        let resp = service
            .search_items(SearchItemsRequest {
                text: q.to_string(),
                filters: SearchFilters::default(),
                limit: Some(20),
                offset: Some(0),
            })
            .expect("hostile query must be safely escaped and never fail");
        assert!(resp.results.len() <= 20);
    }

    // Confirm database intact after injection attempts.
    assert!(service.list_items(None).expect("list intact").len() >= 8);
}

#[test]
fn benchmark_10k_records_search_latency_under_300ms_p95() {
    let dir = TempDir::new().expect("temp dir");
    let service = OrganizerAppService::open_at(dir.path().join("bench_lib")).expect("open");

    // Seed 10,000 synthetic metadata/text records in one fast transaction.
    let inserted = service
        .seed_synthetic_benchmark_records(10_000)
        .expect("seed 10k records");
    assert_eq!(inserted, 10_000);

    // Cold query measurement (first query after seeding).
    let cold_start = Instant::now();
    let cold_resp = service
        .search_items(SearchItemsRequest {
            text: "laptop warranty 7777".to_string(),
            filters: SearchFilters::default(),
            limit: Some(20),
            offset: Some(0),
        })
        .expect("cold search");
    let cold_ms = cold_start.elapsed().as_secs_f64() * 1000.0;
    assert!(!cold_resp.results.is_empty());

    // Warm queries (50 varied queries across 10k corpus).
    let warm_queries = [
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
    let mut warm_latencies_ms = Vec::with_capacity(50);
    for round in 0..5 {
        for q in &warm_queries {
            let start = Instant::now();
            let _ = service
                .search_items(SearchItemsRequest {
                    text: (*q).to_string(),
                    filters: SearchFilters::default(),
                    limit: Some(20),
                    offset: Some(0),
                })
                .expect("warm search");
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            warm_latencies_ms.push(ms);
            let _ = round;
        }
    }

    warm_latencies_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = warm_latencies_ms[warm_latencies_ms.len() / 2];
    let p95_idx = ((warm_latencies_ms.len() as f64) * 0.95).ceil() as usize - 1;
    let p95 = warm_latencies_ms[p95_idx.min(warm_latencies_ms.len() - 1)];
    let max_ms = *warm_latencies_ms.last().unwrap();

    println!(
        "[PHASE06_BENCH_10K] records=10000 cold_ms={cold_ms:.2} warm_p50_ms={p50:.2} warm_p95_ms={p95:.2} warm_max_ms={max_ms:.2}"
    );
    assert!(
        p95 < 300.0,
        "10k corpus warm p95 ({p95:.2} ms) exceeded 300 ms target"
    );
}
