use std::collections::{HashMap, HashSet};
use std::time::Instant;

use rusqlite::{params, types::Value, Connection};
use time::{Duration as TimeDuration, OffsetDateTime};

use crate::domain::error::AppResult;
use crate::domain::models::{ItemKind, ItemStatus, ItemTag, LibraryItem, TagOrigin};
use crate::domain::search::{
    bounded_levenshtein, build_safe_fts5_match, build_safe_snippet, normalize_for_matching,
    parse_currency_value, parse_search_query, DateRangeFilter, ParsedQuery, SearchItemsRequest,
    SearchResponse, SearchResultItem, DEFAULT_SEARCH_LIMIT, MAX_SEARCH_LIMIT,
};
use crate::infrastructure::db::{utc_now_rfc3339, Database};

const MAX_FTS_CANDIDATES: usize = 250;
const MAX_FUZZY_SCAN_ROWS: usize = 500;

struct CandidateRow {
    item: LibraryItem,
    category_label: String,
    raw_bm25: Option<f64>,
}

fn date_cutoff_rfc3339(range: Option<DateRangeFilter>) -> Option<String> {
    let days = match range.unwrap_or(DateRangeFilter::All) {
        DateRangeFilter::All => return None,
        DateRangeFilter::Last7Days => 7,
        DateRangeFilter::Last30Days => 30,
        DateRangeFilter::Last1Year => 365,
    };
    let cutoff = OffsetDateTime::now_utc() - TimeDuration::days(days);
    cutoff
        .format(&time::format_description::well_known::Rfc3339)
        .ok()
}

fn load_tags_batch(
    conn: &Connection,
    item_ids: &[String],
) -> AppResult<HashMap<String, Vec<ItemTag>>> {
    let mut map: HashMap<String, Vec<ItemTag>> = HashMap::new();
    if item_ids.is_empty() {
        return Ok(map);
    }

    let mut stmt = conn.prepare(
        "SELECT t.label, it.origin
         FROM item_tags it
         JOIN tags t ON t.id = it.tag_id
         WHERE it.item_id = ?1
         ORDER BY it.origin ASC, t.normalized_label ASC",
    )?;

    for id in item_ids {
        let rows = stmt.query_map(params![id], |row| {
            let label: String = row.get(0)?;
            let origin_str: String = row.get(1)?;
            Ok(ItemTag {
                label,
                origin: TagOrigin::parse(&origin_str).unwrap_or(TagOrigin::Rule),
            })
        })?;
        let mut tags = Vec::new();
        for r in rows {
            tags.push(r?);
        }
        map.insert(id.clone(), tags);
    }

    Ok(map)
}

fn load_currency_amounts_for_item(conn: &Connection, item_id: &str) -> AppResult<Vec<f64>> {
    let mut stmt = conn.prepare(
        "SELECT value FROM extraction_metadata
         WHERE item_id = ?1 AND field = 'currency_amount'",
    )?;
    let rows = stmt.query_map(params![item_id], |row| row.get::<_, String>(0))?;
    let mut amounts = Vec::new();
    for r in rows {
        let raw = r?;
        if let Some(v) = parse_currency_value(&raw) {
            amounts.push(v);
        }
    }
    Ok(amounts)
}

fn passes_amount_filter(
    conn: &Connection,
    item_id: &str,
    min_amount: Option<f64>,
    max_amount: Option<f64>,
) -> AppResult<bool> {
    if min_amount.is_none() && max_amount.is_none() {
        return Ok(true);
    }
    let amounts = load_currency_amounts_for_item(conn, item_id)?;
    // Unknown numeric metadata MUST NEVER be silently treated as zero!
    if amounts.is_empty() {
        return Ok(false);
    }
    Ok(amounts.into_iter().any(|val| {
        let ok_min = min_amount.is_none_or(|min| val >= min);
        let ok_max = max_amount.is_none_or(|max| val <= max);
        ok_min && ok_max
    }))
}

fn map_candidate_row(row: &rusqlite::Row<'_>, has_bm25: bool) -> rusqlite::Result<CandidateRow> {
    let kind_str: String = row.get("kind")?;
    let status_str: String = row.get("status")?;
    let size_i64: i64 = row.get("size_bytes")?;
    let cat_override: i64 = row.get("category_override")?;
    let title_override: i64 = row.get("title_override")?;
    let category_label: String = row.get("category_label")?;
    let raw_bm25 = if has_bm25 {
        Some(row.get::<_, f64>("bm25_score")?)
    } else {
        None
    };

    Ok(CandidateRow {
        item: LibraryItem {
            id: row.get("id")?,
            display_title: row.get("display_title")?,
            original_name: row.get("original_name")?,
            kind: ItemKind::parse(&kind_str).unwrap_or(ItemKind::Text),
            mime_type: row.get("mime_type")?,
            managed_relpath: row.get("managed_relpath")?,
            size_bytes: u64::try_from(size_i64).unwrap_or(0),
            sha256: row.get("sha256")?,
            source_label: row.get("source_label")?,
            imported_at: row.get("imported_at")?,
            original_modified_at: row.get("original_modified_at")?,
            category_id: row.get("category_id")?,
            category_overridden: cat_override != 0,
            title_overridden: title_override != 0,
            status: ItemStatus::parse(&status_str).unwrap_or(ItemStatus::Failed),
            status_note: row.get("status_note")?,
            diagnostic_code: row.get("diagnostic_code")?,
            extracted_text: row.get("extracted_text")?,
            extraction_version: row.get("extraction_version")?,
            tags: Vec::new(),
        },
        category_label,
        raw_bm25,
    })
}

fn append_structured_where(
    sql: &mut String,
    bind_values: &mut Vec<Value>,
    kind: Option<ItemKind>,
    category_id: Option<&str>,
    date_cutoff: Option<&str>,
) {
    if let Some(k) = kind {
        sql.push_str(" AND i.kind = ?");
        bind_values.push(Value::Text(k.as_str().to_string()));
    }
    if let Some(cat) = category_id {
        if !cat.is_empty() && cat != "all" {
            sql.push_str(" AND i.category_id = ?");
            bind_values.push(Value::Text(cat.to_string()));
        }
    }
    if let Some(cutoff) = date_cutoff {
        sql.push_str(" AND i.imported_at >= ?");
        bind_values.push(Value::Text(cutoff.to_string()));
    }
}

fn query_fts_candidates(
    conn: &Connection,
    fts_match: &str,
    kind: Option<ItemKind>,
    category_id: Option<&str>,
    date_cutoff: Option<&str>,
    limit: usize,
) -> AppResult<Vec<CandidateRow>> {
    let mut sql = String::from(
        "SELECT i.id, i.display_title, i.original_name, i.kind, i.mime_type, i.managed_relpath,
                i.size_bytes, i.sha256, i.source_label, i.imported_at, i.original_modified_at,
                i.category_id, i.category_override, i.title_override, i.status, i.status_note,
                i.diagnostic_code, i.extracted_text, i.extraction_version,
                c.label AS category_label,
                bm25(items_fts, 0.0, 10.0, 8.0, 2.0, 5.0, 4.0) AS bm25_score
         FROM items_fts
         JOIN items i ON i.id = items_fts.item_id
         JOIN categories c ON c.id = i.category_id
         WHERE items_fts MATCH ?",
    );
    let mut values: Vec<Value> = vec![Value::Text(fts_match.to_string())];
    append_structured_where(&mut sql, &mut values, kind, category_id, date_cutoff);
    sql.push_str(" ORDER BY bm25_score ASC, i.imported_at DESC, i.id ASC LIMIT ?");
    values.push(Value::Integer(limit as i64));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |row| {
        map_candidate_row(row, true)
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn query_recent_candidates(
    conn: &Connection,
    kind: Option<ItemKind>,
    category_id: Option<&str>,
    date_cutoff: Option<&str>,
    limit: usize,
    offset: usize,
) -> AppResult<Vec<CandidateRow>> {
    let mut sql = String::from(
        "SELECT i.id, i.display_title, i.original_name, i.kind, i.mime_type, i.managed_relpath,
                i.size_bytes, i.sha256, i.source_label, i.imported_at, i.original_modified_at,
                i.category_id, i.category_override, i.title_override, i.status, i.status_note,
                i.diagnostic_code, i.extracted_text, i.extraction_version,
                c.label AS category_label
         FROM items i
         JOIN categories c ON c.id = i.category_id
         WHERE 1 = 1",
    );
    let mut values: Vec<Value> = Vec::new();
    append_structured_where(&mut sql, &mut values, kind, category_id, date_cutoff);
    sql.push_str(" ORDER BY i.imported_at DESC, i.id ASC LIMIT ? OFFSET ?");
    values.push(Value::Integer(limit as i64));
    values.push(Value::Integer(offset as i64));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |row| {
        map_candidate_row(row, false)
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn count_filtered_items(
    conn: &Connection,
    kind: Option<ItemKind>,
    category_id: Option<&str>,
    date_cutoff: Option<&str>,
) -> AppResult<u64> {
    let mut sql = String::from("SELECT COUNT(1) FROM items i WHERE 1 = 1");
    let mut values: Vec<Value> = Vec::new();
    append_structured_where(&mut sql, &mut values, kind, category_id, date_cutoff);

    let count: i64 = conn.query_row(&sql, rusqlite::params_from_iter(values.iter()), |r| {
        r.get(0)
    })?;
    Ok(u64::try_from(count).unwrap_or(0))
}

fn score_and_explain(cand: &CandidateRow, parsed: &ParsedQuery) -> Option<(f64, Vec<String>)> {
    let norm_title = normalize_for_matching(&cand.item.display_title);
    let norm_name = normalize_for_matching(&cand.item.original_name);
    let norm_text = normalize_for_matching(&cand.item.extracted_text);
    let norm_cat = normalize_for_matching(&cand.category_label);
    let norm_tags: Vec<String> = cand
        .item
        .tags
        .iter()
        .map(|t| normalize_for_matching(&t.label))
        .collect();

    // Normalized FTS5 bm25: FTS5 returns negative lower-is-better scores.
    // Transform monotonically to [0.0, 1.0] before combining with positive factors.
    let bm25_norm = match cand.raw_bm25 {
        Some(raw) => {
            let mag = (-raw).max(0.0);
            mag / (mag + 1.0)
        }
        None => 0.0,
    };

    let mut score = bm25_norm * 45.0;
    let mut reasons: Vec<String> = Vec::new();
    let mut add_reason = |label: &str| {
        if !reasons.iter().any(|r| r == label) {
            reasons.push(label.to_string());
        }
    };

    // Exact phrase checks.
    let mut matched_any = cand.raw_bm25.is_some();
    for phrase in &parsed.phrases {
        let in_title = norm_title.contains(phrase);
        let in_name = norm_name.contains(phrase);
        let in_text = norm_text.contains(phrase);
        if in_title || in_name || in_text {
            matched_any = true;
            score += 25.0;
            if in_title {
                add_reason("Matched title");
            }
            if in_name {
                add_reason("Matched filename");
            }
            if in_text {
                add_reason("Matched document text");
            }
        }
    }

    // Build bounded vocabulary words for typo tolerance check.
    let vocab_words: Vec<&str> = norm_title
        .split_whitespace()
        .chain(norm_name.split_whitespace())
        .chain(norm_cat.split_whitespace())
        .chain(norm_tags.iter().flat_map(|t| t.split_whitespace()))
        .chain(norm_text.split_whitespace().take(180))
        .collect();

    let mut matched_groups = 0usize;
    let mut fuzzy_matches = 0usize;

    for group in &parsed.token_groups {
        let tok = &group.original;
        let mut group_hit = false;

        if norm_title.contains(tok) {
            score += 18.0;
            add_reason("Matched title");
            group_hit = true;
        }
        if norm_name.contains(tok) {
            score += 14.0;
            add_reason("Matched filename");
            group_hit = true;
        }
        if norm_text.contains(tok) {
            score += 8.0;
            add_reason("Matched document text");
            group_hit = true;
        }
        if norm_cat.contains(tok) {
            score += 7.0;
            add_reason("Matched category");
            group_hit = true;
        }
        if norm_tags.iter().any(|t| t.contains(tok)) {
            score += 9.0;
            add_reason("Matched tag");
            group_hit = true;
        }

        if !group_hit {
            for syn in &group.synonyms {
                if norm_title.contains(syn)
                    || norm_name.contains(syn)
                    || norm_text.contains(syn)
                    || norm_cat.contains(syn)
                    || norm_tags.iter().any(|t| t.contains(syn))
                {
                    score += 10.0;
                    add_reason("Matched synonym");
                    if norm_title.contains(syn) {
                        add_reason("Matched title");
                    }
                    if norm_text.contains(syn) {
                        add_reason("Matched document text");
                    }
                    group_hit = true;
                    break;
                }
            }
        }

        if !group_hit && tok.chars().count() >= 4 {
            let max_dist = if tok.chars().count() >= 7 { 2 } else { 1 };
            let best_dist = vocab_words
                .iter()
                .filter_map(|w| bounded_levenshtein(tok, w, max_dist))
                .min();
            if let Some(dist) = best_dist {
                // Apply explicit typo penalty so exact matches always rank ahead.
                let typo_credit = if dist == 1 { 6.0 } else { 3.5 };
                score += typo_credit;
                add_reason("Matched similar spelling");
                fuzzy_matches += 1;
                group_hit = true;
            }
        }

        if group_hit {
            matched_groups += 1;
            matched_any = true;
        }
    }

    if !matched_any {
        return None;
    }

    // Penalize fuzzy-only matches relative to exact lexical matches.
    if fuzzy_matches > 0 {
        score = (score - (fuzzy_matches as f64) * 1.5).max(0.5);
    }

    // Bonus when all token groups matched.
    if !parsed.token_groups.is_empty() && matched_groups == parsed.token_groups.len() {
        score += 12.0;
    }

    Some((score, reasons))
}

pub fn execute_search(db: &Database, req: &SearchItemsRequest) -> AppResult<SearchResponse> {
    let start = Instant::now();
    let limit = req
        .limit
        .unwrap_or(DEFAULT_SEARCH_LIMIT)
        .clamp(1, MAX_SEARCH_LIMIT);
    let offset = req.offset.unwrap_or(0);

    let parsed = parse_search_query(&req.text);
    let date_cutoff = date_cutoff_rfc3339(req.filters.date_range);
    let effective_max_amount = req.filters.max_amount.or(parsed.inferred_max_amount);
    let effective_min_amount = req.filters.min_amount.or(parsed.inferred_min_amount);
    let kind = req.filters.kind;
    let cat_id = req.filters.category_id.as_deref();

    // Case 1: Empty text query -> paginated recent items respecting structured filters.
    if parsed.is_empty() {
        let has_amount_filter = effective_min_amount.is_some() || effective_max_amount.is_some();
        if !has_amount_filter {
            let total_count =
                count_filtered_items(db.conn(), kind, cat_id, date_cutoff.as_deref())?;
            let mut rows = query_recent_candidates(
                db.conn(),
                kind,
                cat_id,
                date_cutoff.as_deref(),
                limit as usize,
                offset as usize,
            )?;
            let ids: Vec<String> = rows.iter().map(|r| r.item.id.clone()).collect();
            let mut tags_map = load_tags_batch(db.conn(), &ids)?;
            let results: Vec<SearchResultItem> = rows
                .drain(..)
                .map(|mut r| {
                    r.item.tags = tags_map.remove(&r.item.id).unwrap_or_default();
                    let snippet = build_safe_snippet(&r.item.extracted_text, &[]);
                    SearchResultItem {
                        item: r.item,
                        snippet,
                        match_reasons: Vec::new(),
                        score: 0.0,
                    }
                })
                .collect();
            let has_more = u64::from(offset) + (results.len() as u64) < total_count;
            return Ok(SearchResponse {
                results,
                total_count,
                has_more,
                limit,
                offset,
                guidance: parsed.guidance,
                elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
            });
        }

        // Empty query WITH explicit numeric amount filter: filter against extracted currency_amount only.
        let mut candidates = query_recent_candidates(
            db.conn(),
            kind,
            cat_id,
            date_cutoff.as_deref(),
            MAX_FUZZY_SCAN_ROWS,
            0,
        )?;
        let mut filtered = Vec::new();
        for cand in candidates.drain(..) {
            if passes_amount_filter(
                db.conn(),
                &cand.item.id,
                effective_min_amount,
                effective_max_amount,
            )? {
                filtered.push(cand);
            }
        }
        let total_count = filtered.len() as u64;
        let slice: Vec<CandidateRow> = filtered
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize)
            .collect();
        let ids: Vec<String> = slice.iter().map(|r| r.item.id.clone()).collect();
        let mut tags_map = load_tags_batch(db.conn(), &ids)?;
        let results: Vec<SearchResultItem> = slice
            .into_iter()
            .map(|mut r| {
                r.item.tags = tags_map.remove(&r.item.id).unwrap_or_default();
                let snippet = build_safe_snippet(&r.item.extracted_text, &[]);
                SearchResultItem {
                    item: r.item,
                    snippet,
                    match_reasons: vec!["Matched amount filter".to_string()],
                    score: 1.0,
                }
            })
            .collect();
        let has_more = u64::from(offset) + (results.len() as u64) < total_count;
        return Ok(SearchResponse {
            results,
            total_count,
            has_more,
            limit,
            offset,
            guidance: parsed.guidance,
            elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        });
    }

    // Case 2: Keyword / phrase / synonym / bounded fuzzy search.
    let mut candidate_map: HashMap<String, CandidateRow> = HashMap::new();

    if let Some(strict_match) = build_safe_fts5_match(&parsed, true) {
        for cand in query_fts_candidates(
            db.conn(),
            &strict_match,
            kind,
            cat_id,
            date_cutoff.as_deref(),
            MAX_FTS_CANDIDATES,
        )? {
            candidate_map.insert(cand.item.id.clone(), cand);
        }
    }

    // Recall fallback: if strict AND query had < 5 hits and multiple terms, pull OR candidates.
    if candidate_map.len() < 5 && (parsed.token_groups.len() + parsed.phrases.len()) > 1 {
        if let Some(broad_match) = build_safe_fts5_match(&parsed, false) {
            for cand in query_fts_candidates(
                db.conn(),
                &broad_match,
                kind,
                cat_id,
                date_cutoff.as_deref(),
                100,
            )? {
                candidate_map.entry(cand.item.id.clone()).or_insert(cand);
            }
        }
    }

    // Bounded typo-tolerance fallback when exact/synonym FTS5 yields < 5 candidates.
    let has_fuzzy_eligible_tokens = parsed
        .token_groups
        .iter()
        .any(|g| g.original.chars().count() >= 4);
    if candidate_map.len() < 5 && has_fuzzy_eligible_tokens {
        let scan_rows = query_recent_candidates(
            db.conn(),
            kind,
            cat_id,
            date_cutoff.as_deref(),
            MAX_FUZZY_SCAN_ROWS,
            0,
        )?;
        for cand in scan_rows {
            candidate_map.entry(cand.item.id.clone()).or_insert(cand);
        }
    }

    let mut candidates: Vec<CandidateRow> = candidate_map.into_values().collect();
    let cand_ids: Vec<String> = candidates.iter().map(|c| c.item.id.clone()).collect();
    let mut tags_map = load_tags_batch(db.conn(), &cand_ids)?;

    let snippet_terms = parsed.all_expanded_terms();
    let mut scored: Vec<SearchResultItem> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for mut cand in candidates.drain(..) {
        if !seen_ids.insert(cand.item.id.clone()) {
            continue;
        }
        cand.item.tags = tags_map.remove(&cand.item.id).unwrap_or_default();

        if !passes_amount_filter(
            db.conn(),
            &cand.item.id,
            effective_min_amount,
            effective_max_amount,
        )? {
            continue;
        }

        if let Some((score, mut reasons)) = score_and_explain(&cand, &parsed) {
            if effective_min_amount.is_some() || effective_max_amount.is_some() {
                reasons.push("Matched amount filter".to_string());
            }
            let snippet = build_safe_snippet(&cand.item.extracted_text, &snippet_terms);
            scored.push(SearchResultItem {
                item: cand.item,
                snippet,
                match_reasons: reasons,
                score,
            });
        }
    }

    // Deterministic ordering: score DESC, imported_at DESC, item.id ASC.
    scored.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| b.item.imported_at.cmp(&a.item.imported_at))
            .then_with(|| a.item.id.cmp(&b.item.id))
    });

    let total_count = scored.len() as u64;
    let page: Vec<SearchResultItem> = scored
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect();
    let has_more = u64::from(offset) + (page.len() as u64) < total_count;

    let guidance = parsed.guidance.or_else(|| {
        if page.is_empty() {
            Some(
                "No matches found. Offline keyword search matches titles, filenames, extracted text, and curated English/Filipino synonyms. Try simpler words or clear filters."
                    .to_string(),
            )
        } else {
            None
        }
    });

    Ok(SearchResponse {
        results: page,
        total_count,
        has_more,
        limit,
        offset,
        guidance,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

/// Inserts `count` synthetic benchmark records in a single SQLite transaction for
/// deterministic 10k latency measurement (never called in production UI).
pub fn seed_synthetic_benchmark_records(db: &mut Database, count: u32) -> AppResult<u32> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;

    let templates = [
        (
            "receipts",
            "Receipts & Warranty",
            "image",
            "Northstar Laptop Warranty Receipt",
            "Official receipt laptop warranty total PHP 42,500.00 electronics",
        ),
        (
            "study",
            "Study & Reference",
            "text",
            "CS204 Networking Subnet Study Notes",
            "IPv4 networking subnet CIDR study notes exam reviewer chapter",
        ),
        (
            "housing",
            "Housing & Listings",
            "image",
            "Studio Apartment Mandaluyong Listing",
            "Studio apartment Mandaluyong condo monthly rent lease deposit",
        ),
        (
            "documents",
            "Documents",
            "pdf",
            "Operations Analyst Resume",
            "Curriculum vitae resume employment experience certificate",
        ),
    ];

    {
        let mut item_stmt = tx.prepare(
            "INSERT INTO items (
                id, display_title, original_name, kind, mime_type, managed_relpath,
                size_bytes, sha256, source_label, imported_at, original_modified_at,
                category_id, category_override, title_override, status, status_note,
                diagnostic_code, extracted_text, extraction_version
             ) VALUES (
                ?1, ?2, ?3, ?4, 'text/plain', NULL,
                256, NULL, 'Synthetic benchmark', ?5, NULL,
                ?6, 0, 0, 'ready', NULL,
                NULL, ?7, 2
             )",
        )?;
        let mut fts_stmt = tx.prepare(
            "INSERT INTO items_fts (
                item_id, display_title, original_name, extracted_text, tags_text, category_label
             ) VALUES (?1, ?2, ?3, ?4, '', ?5)",
        )?;

        for i in 0..count {
            let (cat_id, cat_label, kind, title_base, body_base) =
                templates[(i as usize) % templates.len()];
            let id = format!("bench-{i:06}");
            let title = format!("{title_base} #{i}");
            let orig = format!("synthetic_{i:06}.txt");
            let body = format!("{body_base} record number {i} batch benchmark");

            item_stmt.execute(params![id, title, orig, kind, now, cat_id, body])?;
            fts_stmt.execute(params![id, title, orig, body, cat_label])?;
        }
    }

    tx.commit()?;
    Ok(count)
}
