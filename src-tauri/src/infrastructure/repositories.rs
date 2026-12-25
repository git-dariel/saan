use std::collections::{BTreeMap, HashSet};

use rusqlite::{params, types::Value, Connection, OptionalExtension, Row, Transaction};

use crate::domain::classification::ExtractedField;
use crate::domain::error::{AppError, AppResult};
use crate::domain::models::{
    AppSettings, BatchProgressSnapshot, Category, ClaimedJob, ItemKind, ItemStatus, ItemTag,
    JobItemSnapshot, LibraryItem, LibraryQueryRequest, LibraryQueryResponse, LibrarySortBy,
    NewManagedFileItem, StorageSummary, SystemExtractionUpdate, TagOrigin,
};
use crate::domain::validation::normalize_tag;
use crate::infrastructure::db::{delete_item_fts, sync_item_fts, utc_now_rfc3339, Database};

const SETTINGS_KEY_V1: &str = "app_settings_v1";

fn map_item_row(row: &Row<'_>) -> rusqlite::Result<LibraryItem> {
    let kind_str: String = row.get("kind")?;
    let status_str: String = row.get("status")?;
    let size_i64: i64 = row.get("size_bytes")?;
    let cat_override: i64 = row.get("category_override")?;
    let title_override: i64 = row.get("title_override")?;

    Ok(LibraryItem {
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
    })
}

fn load_item_tags(conn: &Connection, item_id: &str) -> AppResult<Vec<ItemTag>> {
    let mut stmt = conn.prepare(
        "SELECT t.label, it.origin
         FROM item_tags it
         JOIN tags t ON t.id = it.tag_id
         WHERE it.item_id = ?1
         ORDER BY it.origin ASC, t.normalized_label ASC",
    )?;
    let rows = stmt.query_map(params![item_id], |row| {
        let label: String = row.get(0)?;
        let origin_str: String = row.get(1)?;
        Ok(ItemTag {
            label,
            origin: TagOrigin::parse(&origin_str).unwrap_or(TagOrigin::Rule),
        })
    })?;
    let mut tags = Vec::new();
    for row in rows {
        tags.push(row?);
    }
    Ok(tags)
}

fn upsert_tag_in_tx(tx: &Transaction<'_>, raw_tag: &str) -> AppResult<i64> {
    let (label, normalized) = normalize_tag(raw_tag)?;
    tx.execute(
        "INSERT INTO tags (label, normalized_label)
         VALUES (?1, ?2)
         ON CONFLICT(normalized_label) DO NOTHING",
        params![label, normalized],
    )?;
    let tag_id: i64 = tx.query_row(
        "SELECT id FROM tags WHERE normalized_label = ?1",
        params![normalized],
        |row| row.get(0),
    )?;
    Ok(tag_id)
}

pub fn list_categories(db: &Database) -> AppResult<Vec<Category>> {
    let mut stmt = db.conn().prepare(
        "SELECT id, label, is_builtin
         FROM categories
         ORDER BY is_builtin DESC, label ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        let builtin: i64 = row.get(2)?;
        Ok(Category {
            id: row.get(0)?,
            label: row.get(1)?,
            is_builtin: builtin != 0,
        })
    })?;
    let mut categories = Vec::new();
    for row in rows {
        categories.push(row?);
    }
    Ok(categories)
}

pub fn category_exists(conn: &Connection, category_id: &str) -> AppResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(1) FROM categories WHERE id = ?1",
        params![category_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

pub fn find_item_id_by_sha256(db: &Database, sha256: &str) -> AppResult<Option<String>> {
    let found = db
        .conn()
        .query_row(
            "SELECT id FROM items WHERE sha256 = ?1",
            params![sha256],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(found)
}

#[allow(clippy::too_many_arguments)]
pub fn insert_inline_item(
    db: &mut Database,
    id: &str,
    display_title: &str,
    original_name: &str,
    kind: ItemKind,
    mime_type: &str,
    size_bytes: u64,
    source_label: Option<&str>,
    category_id: &str,
    extracted_text: &str,
    initial_tags: &[&str],
) -> AppResult<LibraryItem> {
    let imported_at = utc_now_rfc3339();
    let size_i64 = i64::try_from(size_bytes)
        .map_err(|_| AppError::LimitExceeded("Item size exceeds supported range.".to_string()))?;

    let tx = db.conn_mut().transaction()?;
    if !category_exists(&tx, category_id)? {
        return Err(AppError::NotFound("category".to_string()));
    }

    tx.execute(
        "INSERT INTO items (
            id, display_title, original_name, kind, mime_type, managed_relpath,
            size_bytes, sha256, source_label, imported_at, original_modified_at,
            category_id, category_override, title_override, status, status_note,
            diagnostic_code, extracted_text, extraction_version
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, NULL,
            ?6, NULL, ?7, ?8, NULL,
            ?9, 0, 0, 'ready', NULL,
            NULL, ?10, 1
        )",
        params![
            id,
            display_title,
            original_name,
            kind.as_str(),
            mime_type,
            size_i64,
            source_label,
            imported_at,
            category_id,
            extracted_text
        ],
    )?;

    for raw_tag in initial_tags {
        let tag_id = upsert_tag_in_tx(&tx, raw_tag)?;
        tx.execute(
            "INSERT OR IGNORE INTO item_tags (item_id, tag_id, origin) VALUES (?1, ?2, 'rule')",
            params![id, tag_id],
        )?;
    }

    sync_item_fts(&tx, id)?;
    tx.commit()?;

    get_item(db, id)?.ok_or_else(|| AppError::Internal("Inserted item missing".to_string()))
}

pub fn insert_managed_file_item(
    db: &mut Database,
    record: &NewManagedFileItem,
) -> AppResult<LibraryItem> {
    let imported_at = utc_now_rfc3339();
    let size_i64 = i64::try_from(record.size_bytes)
        .map_err(|_| AppError::LimitExceeded("Item size exceeds supported range.".to_string()))?;

    let tx = db.conn_mut().transaction()?;
    if !category_exists(&tx, &record.category_id)? {
        return Err(AppError::NotFound("category".to_string()));
    }

    let dup: Option<String> = tx
        .query_row(
            "SELECT id FROM items WHERE sha256 = ?1",
            params![record.sha256],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(existing_item_id) = dup {
        return Err(AppError::DuplicateFile { existing_item_id });
    }

    tx.execute(
        "INSERT INTO items (
            id, display_title, original_name, kind, mime_type, managed_relpath,
            size_bytes, sha256, source_label, imported_at, original_modified_at,
            category_id, category_override, title_override, status, status_note,
            diagnostic_code, extracted_text, extraction_version
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11,
            ?12, 0, 0, ?13, NULL,
            NULL, '', 0
        )",
        params![
            record.id,
            record.display_title,
            record.original_name,
            record.kind.as_str(),
            record.mime_type,
            record.managed_relpath,
            size_i64,
            record.sha256,
            record.source_label,
            imported_at,
            record.original_modified_at,
            record.category_id,
            record.status.as_str(),
        ],
    )?;

    sync_item_fts(&tx, &record.id)?;
    tx.commit()?;

    get_item(db, &record.id)?.ok_or_else(|| AppError::Internal("Inserted item missing".to_string()))
}

pub fn get_item(db: &Database, item_id: &str) -> AppResult<Option<LibraryItem>> {
    let mut item_opt = db
        .conn()
        .query_row(
            "SELECT id, display_title, original_name, kind, mime_type, managed_relpath,
                    size_bytes, sha256, source_label, imported_at, original_modified_at,
                    category_id, category_override, title_override, status, status_note,
                    diagnostic_code, extracted_text, extraction_version
             FROM items
             WHERE id = ?1",
            params![item_id],
            map_item_row,
        )
        .optional()?;

    if let Some(ref mut item) = item_opt {
        item.tags = load_item_tags(db.conn(), &item.id)?;
    }

    Ok(item_opt)
}

pub fn list_items(db: &Database, limit: Option<u32>) -> AppResult<Vec<LibraryItem>> {
    let cap = i64::from(limit.unwrap_or(500).min(2000));
    let mut stmt = db.conn().prepare(
        "SELECT id, display_title, original_name, kind, mime_type, managed_relpath,
                size_bytes, sha256, source_label, imported_at, original_modified_at,
                category_id, category_override, title_override, status, status_note,
                diagnostic_code, extracted_text, extraction_version
         FROM items
         ORDER BY imported_at DESC, id ASC
         LIMIT ?1",
    )?;

    let rows = stmt.query_map(params![cap], map_item_row)?;
    let mut items = Vec::new();
    for row in rows {
        let mut item = row?;
        item.tags = load_item_tags(db.conn(), &item.id)?;
        items.push(item);
    }
    Ok(items)
}

pub fn query_library_items(
    db: &Database,
    req: &LibraryQueryRequest,
) -> AppResult<LibraryQueryResponse> {
    let limit = req.limit.unwrap_or(40).clamp(1, 200);
    let offset = req.offset.unwrap_or(0);

    let mut where_clause = String::from("WHERE 1 = 1");
    let mut values: Vec<Value> = Vec::new();

    if let Some(kind) = req.kind {
        where_clause.push_str(" AND kind = ?");
        values.push(Value::Text(kind.as_str().to_string()));
    }
    if let Some(ref cat) = req.category_id {
        if !cat.is_empty() && cat != "all" {
            where_clause.push_str(" AND category_id = ?");
            values.push(Value::Text(cat.clone()));
        }
    }
    if let Some(status) = req.status {
        where_clause.push_str(" AND status = ?");
        values.push(Value::Text(status.as_str().to_string()));
    }

    let count_sql = format!("SELECT COUNT(1) FROM items {where_clause}");
    let total_i64: i64 = db.conn().query_row(
        &count_sql,
        rusqlite::params_from_iter(values.iter()),
        |row| row.get(0),
    )?;
    let total_count = u64::try_from(total_i64).unwrap_or(0);

    let order_by = match req.sort_by {
        LibrarySortBy::Newest => "ORDER BY imported_at DESC, id ASC",
        LibrarySortBy::Oldest => "ORDER BY imported_at ASC, id ASC",
        LibrarySortBy::Title => "ORDER BY display_title COLLATE NOCASE ASC, id ASC",
    };

    let data_sql = format!(
        "SELECT id, display_title, original_name, kind, mime_type, managed_relpath,
                size_bytes, sha256, source_label, imported_at, original_modified_at,
                category_id, category_override, title_override, status, status_note,
                diagnostic_code, extracted_text, extraction_version
         FROM items
         {where_clause}
         {order_by}
         LIMIT ? OFFSET ?"
    );

    let mut page_values = values;
    page_values.push(Value::Integer(i64::from(limit)));
    page_values.push(Value::Integer(i64::from(offset)));

    let mut stmt = db.conn().prepare(&data_sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(page_values.iter()), map_item_row)?;
    let mut items = Vec::new();
    for row in rows {
        let mut item = row?;
        item.tags = load_item_tags(db.conn(), &item.id)?;
        items.push(item);
    }

    let has_more = u64::from(offset) + (items.len() as u64) < total_count;
    Ok(LibraryQueryResponse {
        items,
        total_count,
        has_more,
        limit,
        offset,
    })
}

pub fn update_user_title(
    db: &mut Database,
    item_id: &str,
    new_title: &str,
) -> AppResult<LibraryItem> {
    let tx = db.conn_mut().transaction()?;
    let affected = tx.execute(
        "UPDATE items
         SET display_title = ?1, title_override = 1
         WHERE id = ?2",
        params![new_title, item_id],
    )?;
    if affected == 0 {
        return Err(AppError::NotFound("item".to_string()));
    }
    sync_item_fts(&tx, item_id)?;
    tx.commit()?;

    get_item(db, item_id)?.ok_or_else(|| AppError::NotFound("item".to_string()))
}

pub fn update_user_category(
    db: &mut Database,
    item_id: &str,
    category_id: &str,
) -> AppResult<LibraryItem> {
    let tx = db.conn_mut().transaction()?;
    if !category_exists(&tx, category_id)? {
        return Err(AppError::NotFound("category".to_string()));
    }
    let affected = tx.execute(
        "UPDATE items
         SET category_id = ?1, category_override = 1
         WHERE id = ?2",
        params![category_id, item_id],
    )?;
    if affected == 0 {
        return Err(AppError::NotFound("item".to_string()));
    }
    sync_item_fts(&tx, item_id)?;
    tx.commit()?;

    get_item(db, item_id)?.ok_or_else(|| AppError::NotFound("item".to_string()))
}

/// Applies automated extraction/classification output while strictly preserving
/// any user-overridden display title, category, and manual tags.
pub fn apply_system_extraction_update(
    db: &mut Database,
    update: &SystemExtractionUpdate,
) -> AppResult<LibraryItem> {
    let tx = db.conn_mut().transaction()?;

    let existing: Option<(i64, i64)> = tx
        .query_row(
            "SELECT title_override, category_override FROM items WHERE id = ?1",
            params![update.item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    let Some((title_override, category_override)) = existing else {
        return Err(AppError::NotFound("item".to_string()));
    };

    if title_override == 0 {
        if let Some(ref suggested_title) = update.suggested_title {
            tx.execute(
                "UPDATE items SET display_title = ?1 WHERE id = ?2",
                params![suggested_title, update.item_id],
            )?;
        }
    }

    if category_override == 0 {
        if let Some(ref suggested_cat) = update.suggested_category_id {
            if category_exists(&tx, suggested_cat)? {
                tx.execute(
                    "UPDATE items SET category_id = ?1 WHERE id = ?2",
                    params![suggested_cat, update.item_id],
                )?;
            }
        }
    }

    tx.execute(
        "UPDATE items
         SET extracted_text = ?1,
             status = ?2,
             status_note = ?3,
             diagnostic_code = ?4,
             extraction_version = ?5
         WHERE id = ?6",
        params![
            update.extracted_text,
            update.status.as_str(),
            update.status_note,
            update.diagnostic_code,
            update.extraction_version,
            update.item_id
        ],
    )?;

    // Replace rule-generated tags while leaving manual tags intact.
    tx.execute(
        "DELETE FROM item_tags WHERE item_id = ?1 AND origin = 'rule'",
        params![update.item_id],
    )?;
    for raw_tag in &update.rule_tags {
        let tag_id = upsert_tag_in_tx(&tx, raw_tag)?;
        tx.execute(
            "INSERT OR IGNORE INTO item_tags (item_id, tag_id, origin) VALUES (?1, ?2, 'rule')",
            params![update.item_id, tag_id],
        )?;
    }

    sync_item_fts(&tx, &update.item_id)?;
    tx.commit()?;

    get_item(db, &update.item_id)?.ok_or_else(|| AppError::NotFound("item".to_string()))
}

pub fn add_item_tag(
    db: &mut Database,
    item_id: &str,
    raw_tag: &str,
    origin: TagOrigin,
) -> AppResult<LibraryItem> {
    let tx = db.conn_mut().transaction()?;
    let exists: i64 = tx.query_row(
        "SELECT COUNT(1) FROM items WHERE id = ?1",
        params![item_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(AppError::NotFound("item".to_string()));
    }

    let tag_id = upsert_tag_in_tx(&tx, raw_tag)?;
    tx.execute(
        "INSERT INTO item_tags (item_id, tag_id, origin)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(item_id, tag_id) DO UPDATE SET
            origin = CASE WHEN item_tags.origin = 'manual' OR excluded.origin = 'manual'
                          THEN 'manual' ELSE 'rule' END",
        params![item_id, tag_id, origin.as_str()],
    )?;
    sync_item_fts(&tx, item_id)?;
    tx.commit()?;

    get_item(db, item_id)?.ok_or_else(|| AppError::NotFound("item".to_string()))
}

pub fn remove_item_tag(db: &mut Database, item_id: &str, raw_tag: &str) -> AppResult<LibraryItem> {
    let (_, normalized) = normalize_tag(raw_tag)?;
    let tx = db.conn_mut().transaction()?;
    tx.execute(
        "DELETE FROM item_tags
         WHERE item_id = ?1
           AND tag_id IN (SELECT id FROM tags WHERE normalized_label = ?2)",
        params![item_id, normalized],
    )?;
    sync_item_fts(&tx, item_id)?;
    tx.commit()?;

    get_item(db, item_id)?.ok_or_else(|| AppError::NotFound("item".to_string()))
}

/// Deletes an item record (cascading tags, jobs, extraction_metadata) and removes
/// its FTS5 entry atomically. Returns the item's `managed_relpath` (if any) so the
/// caller can safely remove the owned managed file.
pub fn delete_item(db: &mut Database, item_id: &str) -> AppResult<Option<String>> {
    let tx = db.conn_mut().transaction()?;
    let relpath_opt: Option<Option<String>> = tx
        .query_row(
            "SELECT managed_relpath FROM items WHERE id = ?1",
            params![item_id],
            |row| row.get(0),
        )
        .optional()?;

    let Some(managed_relpath) = relpath_opt else {
        return Err(AppError::NotFound("item".to_string()));
    };

    delete_item_fts(&tx, item_id)?;
    tx.execute("DELETE FROM items WHERE id = ?1", params![item_id])?;
    tx.commit()?;
    Ok(managed_relpath)
}

pub fn list_all_managed_relpaths(db: &Database) -> AppResult<HashSet<String>> {
    let mut stmt = db
        .conn()
        .prepare("SELECT managed_relpath FROM items WHERE managed_relpath IS NOT NULL")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut set = HashSet::new();
    for row in rows {
        set.insert(row?);
    }
    Ok(set)
}

pub fn reset_interrupted_jobs(db: &mut Database) -> AppResult<u64> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;
    let count = tx.execute(
        "UPDATE jobs SET state = 'queued', updated_at = ?1 WHERE state = 'processing'",
        params![now],
    )?;
    tx.execute(
        "UPDATE items SET status = 'queued' WHERE status = 'processing'",
        [],
    )?;
    tx.commit()?;
    Ok(count as u64)
}

pub fn create_import_batch(db: &mut Database, batch_id: &str, total_items: u64) -> AppResult<()> {
    let now = utc_now_rfc3339();
    let total_i64 = i64::try_from(total_items).unwrap_or(0);
    db.conn().execute(
        "INSERT INTO import_batches (id, total_items, created_at, cancelled)
         VALUES (?1, ?2, ?3, 0)",
        params![batch_id, total_i64, now],
    )?;
    Ok(())
}

pub fn insert_managed_file_item_with_job(
    db: &mut Database,
    record: &NewManagedFileItem,
    batch_id: &str,
    job_id: &str,
) -> AppResult<LibraryItem> {
    let now = utc_now_rfc3339();
    let size_i64 = i64::try_from(record.size_bytes)
        .map_err(|_| AppError::LimitExceeded("Item size exceeds supported range.".to_string()))?;

    let tx = db.conn_mut().transaction()?;
    if !category_exists(&tx, &record.category_id)? {
        return Err(AppError::NotFound("category".to_string()));
    }

    let dup: Option<String> = tx
        .query_row(
            "SELECT id FROM items WHERE sha256 = ?1",
            params![record.sha256],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(existing_item_id) = dup {
        return Err(AppError::DuplicateFile { existing_item_id });
    }

    tx.execute(
        "INSERT INTO items (
            id, display_title, original_name, kind, mime_type, managed_relpath,
            size_bytes, sha256, source_label, imported_at, original_modified_at,
            category_id, category_override, title_override, status, status_note,
            diagnostic_code, extracted_text, extraction_version
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11,
            ?12, 0, 0, 'queued', NULL,
            NULL, '', 0
        )",
        params![
            record.id,
            record.display_title,
            record.original_name,
            record.kind.as_str(),
            record.mime_type,
            record.managed_relpath,
            size_i64,
            record.sha256,
            record.source_label,
            now,
            record.original_modified_at,
            record.category_id,
        ],
    )?;

    tx.execute(
        "INSERT INTO jobs (
            id, item_id, batch_id, job_type, state, attempts, progress_count,
            progress_total, safe_error_code, created_at, updated_at
        ) VALUES (
            ?1, ?2, ?3, 'ingest_verify', 'queued', 0, 0, 1, NULL, ?4, ?4
        )",
        params![job_id, record.id, batch_id, now],
    )?;

    sync_item_fts(&tx, &record.id)?;
    tx.commit()?;

    get_item(db, &record.id)?.ok_or_else(|| AppError::Internal("Inserted item missing".to_string()))
}

pub fn claim_next_queued_job(db: &mut Database) -> AppResult<Option<ClaimedJob>> {
    let tx = db.conn_mut().transaction()?;

    let next: Option<(String, Option<String>, String, String, i64)> = tx
        .query_row(
            "SELECT j.id, j.batch_id, j.item_id, j.job_type, j.attempts
             FROM jobs j
             LEFT JOIN import_batches b ON b.id = j.batch_id
             WHERE j.state = 'queued'
               AND (b.cancelled IS NULL OR b.cancelled = 0)
             ORDER BY j.created_at ASC, j.id ASC
             LIMIT 1",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?;

    let Some((job_id, batch_id, item_id, job_type, prev_attempts)) = next else {
        return Ok(None);
    };

    let now = utc_now_rfc3339();
    let attempts = prev_attempts + 1;
    tx.execute(
        "UPDATE jobs
         SET state = 'processing', attempts = ?1, updated_at = ?2
         WHERE id = ?3",
        params![attempts, now, job_id],
    )?;
    tx.execute(
        "UPDATE items
         SET status = 'processing'
         WHERE id = ?1",
        params![item_id],
    )?;
    tx.commit()?;

    Ok(Some(ClaimedJob {
        job_id,
        batch_id,
        item_id,
        job_type,
        attempts,
    }))
}

#[allow(clippy::too_many_arguments)]
pub fn finish_job(
    db: &mut Database,
    job_id: &str,
    item_id: &str,
    final_state: ItemStatus,
    status_note: Option<&str>,
    safe_error_code: Option<&str>,
    extracted_text: Option<&str>,
    extraction_version: Option<i64>,
    suggested_category_id: Option<&str>,
    rule_tags: Option<&[String]>,
    extracted_fields: Option<&[ExtractedField]>,
) -> AppResult<()> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;

    tx.execute(
        "UPDATE jobs
         SET state = ?1,
             progress_count = CASE WHEN ?1 IN ('ready', 'partial') THEN 1 ELSE 0 END,
             safe_error_code = ?2,
             updated_at = ?3
         WHERE id = ?4",
        params![final_state.as_str(), safe_error_code, now, job_id],
    )?;

    // Respect user category override atomically inside this transaction.
    if let Some(cat_id) = suggested_category_id {
        let cat_override: Option<i64> = tx
            .query_row(
                "SELECT category_override FROM items WHERE id = ?1",
                params![item_id],
                |row| row.get(0),
            )
            .optional()?;
        if cat_override == Some(0) && category_exists(&tx, cat_id)? {
            tx.execute(
                "UPDATE items SET category_id = ?1 WHERE id = ?2",
                params![cat_id, item_id],
            )?;
        }
    }

    if let Some(text) = extracted_text {
        tx.execute(
            "UPDATE items
             SET status = ?1,
                 status_note = ?2,
                 diagnostic_code = ?3,
                 extracted_text = ?4,
                 extraction_version = COALESCE(?5, extraction_version)
             WHERE id = ?6",
            params![
                final_state.as_str(),
                status_note,
                safe_error_code,
                text,
                extraction_version,
                item_id
            ],
        )?;
    } else {
        tx.execute(
            "UPDATE items
             SET status = ?1,
                 status_note = ?2,
                 diagnostic_code = ?3,
                 extraction_version = COALESCE(?4, extraction_version)
             WHERE id = ?5",
            params![
                final_state.as_str(),
                status_note,
                safe_error_code,
                extraction_version,
                item_id
            ],
        )?;
    }

    if let Some(tags) = rule_tags {
        tx.execute(
            "DELETE FROM item_tags WHERE item_id = ?1 AND origin = 'rule'",
            params![item_id],
        )?;
        for raw_tag in tags {
            let tag_id = upsert_tag_in_tx(&tx, raw_tag)?;
            tx.execute(
                "INSERT OR IGNORE INTO item_tags (item_id, tag_id, origin) VALUES (?1, ?2, 'rule')",
                params![item_id, tag_id],
            )?;
        }
    }

    if let Some(fields) = extracted_fields {
        tx.execute(
            "DELETE FROM extraction_metadata WHERE item_id = ?1 AND user_confirmed = 0",
            params![item_id],
        )?;
        for f in fields {
            tx.execute(
                "INSERT INTO extraction_metadata (
                    item_id, field, value, source_range, rule_id, user_confirmed
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![item_id, f.field, f.value, f.source_range, f.rule_id],
            )?;
        }
    }

    sync_item_fts(&tx, item_id)?;
    tx.commit()?;
    Ok(())
}

pub fn save_extracted_fields(
    db: &mut Database,
    item_id: &str,
    fields: &[ExtractedField],
) -> AppResult<()> {
    let tx = db.conn_mut().transaction()?;
    tx.execute(
        "DELETE FROM extraction_metadata WHERE item_id = ?1 AND user_confirmed = 0",
        params![item_id],
    )?;
    for f in fields {
        tx.execute(
            "INSERT INTO extraction_metadata (
                item_id, field, value, source_range, rule_id, user_confirmed
             ) VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![item_id, f.field, f.value, f.source_range, f.rule_id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn list_item_extracted_fields(db: &Database, item_id: &str) -> AppResult<Vec<ExtractedField>> {
    let mut stmt = db.conn().prepare(
        "SELECT field, value, source_range, rule_id, user_confirmed
         FROM extraction_metadata
         WHERE item_id = ?1
         ORDER BY id ASC",
    )?;
    let rows = stmt.query_map(params![item_id], |row| {
        let confirmed: i64 = row.get(4)?;
        Ok(ExtractedField {
            field: row.get(0)?,
            value: row.get(1)?,
            source_range: row.get(2)?,
            rule_id: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
            user_confirmed: confirmed != 0,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn enqueue_reprocess_job(db: &mut Database, item_id: &str, job_id: &str) -> AppResult<()> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;

    let exists: i64 = tx.query_row(
        "SELECT COUNT(1) FROM items WHERE id = ?1",
        params![item_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(AppError::NotFound("item".to_string()));
    }

    let in_flight: i64 = tx.query_row(
        "SELECT COUNT(1) FROM jobs
         WHERE item_id = ?1 AND state IN ('queued', 'processing')",
        params![item_id],
        |row| row.get(0),
    )?;
    if in_flight > 0 {
        return Err(AppError::Validation(
            "This item already has a processing job queued or running.".to_string(),
        ));
    }

    tx.execute(
        "UPDATE items
         SET status = 'queued', status_note = NULL, diagnostic_code = NULL
         WHERE id = ?1",
        params![item_id],
    )?;

    tx.execute(
        "INSERT INTO jobs (
            id, item_id, batch_id, job_type, state, attempts, progress_count,
            progress_total, safe_error_code, created_at, updated_at
         ) VALUES (
            ?1, ?2, NULL, 'reprocess', 'queued', 0, 0, 1, NULL, ?3, ?3
         )",
        params![job_id, item_id, now],
    )?;

    tx.commit()?;
    Ok(())
}

/// Enqueues a tracked background reprocess batch for every managed item currently
/// in `partial` or `failed` status that does not already have an active job.
pub fn enqueue_reprocess_incomplete_items(
    db: &mut Database,
    batch_id: &str,
) -> AppResult<Option<BatchProgressSnapshot>> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;

    let item_ids: Vec<String> = {
        let mut stmt = tx.prepare(
            "SELECT i.id
             FROM items i
             WHERE i.status IN ('partial', 'failed')
               AND i.managed_relpath IS NOT NULL
               AND NOT EXISTS (
                   SELECT 1 FROM jobs j
                   WHERE j.item_id = i.id AND j.state IN ('queued', 'processing')
               )
             ORDER BY i.imported_at DESC, i.id ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        out
    };

    if item_ids.is_empty() {
        return Ok(None);
    }

    tx.execute(
        "INSERT INTO import_batches (id, total_items, created_at, cancelled)
         VALUES (?1, ?2, ?3, 0)",
        params![batch_id, item_ids.len() as i64, now],
    )?;

    for item_id in &item_ids {
        let job_id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "UPDATE items
             SET status = 'queued', status_note = NULL, diagnostic_code = NULL
             WHERE id = ?1",
            params![item_id],
        )?;
        tx.execute(
            "INSERT INTO jobs (
                id, item_id, batch_id, job_type, state, attempts, progress_count,
                progress_total, safe_error_code, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, 'reprocess', 'queued', 0, 0, 1, NULL, ?4, ?4
             )",
            params![job_id, item_id, batch_id, now],
        )?;
    }

    tx.commit()?;
    get_batch_progress(db, batch_id)
}

pub fn is_batch_cancelled(db: &Database, batch_id: &str) -> AppResult<bool> {
    let cancelled: Option<i64> = db
        .conn()
        .query_row(
            "SELECT cancelled FROM import_batches WHERE id = ?1",
            params![batch_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(cancelled.unwrap_or(0) != 0)
}

pub fn cancel_batch_jobs(db: &mut Database, batch_id: &str) -> AppResult<BatchProgressSnapshot> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;

    let exists: i64 = tx.query_row(
        "SELECT COUNT(1) FROM import_batches WHERE id = ?1",
        params![batch_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(AppError::NotFound("import batch".to_string()));
    }

    tx.execute(
        "UPDATE import_batches SET cancelled = 1 WHERE id = ?1",
        params![batch_id],
    )?;

    tx.execute(
        "UPDATE items
         SET status = 'cancelled',
             status_note = 'Cancelled before processing finished.'
         WHERE id IN (
             SELECT item_id FROM jobs WHERE batch_id = ?1 AND state = 'queued'
         )",
        params![batch_id],
    )?;

    tx.execute(
        "UPDATE jobs
         SET state = 'cancelled', updated_at = ?1
         WHERE batch_id = ?2 AND state = 'queued'",
        params![now, batch_id],
    )?;

    tx.commit()?;
    get_batch_progress(db, batch_id)?.ok_or_else(|| AppError::NotFound("import batch".to_string()))
}

pub fn retry_batch_jobs(
    db: &mut Database,
    batch_id: &str,
) -> AppResult<(BatchProgressSnapshot, u64)> {
    let now = utc_now_rfc3339();
    let tx = db.conn_mut().transaction()?;

    let exists: i64 = tx.query_row(
        "SELECT COUNT(1) FROM import_batches WHERE id = ?1",
        params![batch_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Err(AppError::NotFound("import batch".to_string()));
    }

    tx.execute(
        "UPDATE import_batches SET cancelled = 0 WHERE id = ?1",
        params![batch_id],
    )?;

    tx.execute(
        "UPDATE items
         SET status = 'queued', status_note = NULL, diagnostic_code = NULL
         WHERE id IN (
             SELECT item_id FROM jobs
             WHERE batch_id = ?1 AND state IN ('failed', 'cancelled')
         )",
        params![batch_id],
    )?;

    let requeued = tx.execute(
        "UPDATE jobs
         SET state = 'queued', safe_error_code = NULL, updated_at = ?1
         WHERE batch_id = ?2 AND state IN ('failed', 'cancelled')",
        params![now, batch_id],
    )?;

    tx.commit()?;
    let snapshot = get_batch_progress(db, batch_id)?
        .ok_or_else(|| AppError::NotFound("import batch".to_string()))?;
    Ok((snapshot, requeued as u64))
}

pub fn get_batch_progress(
    db: &Database,
    batch_id: &str,
) -> AppResult<Option<BatchProgressSnapshot>> {
    let batch_row: Option<(String, i64)> = db
        .conn()
        .query_row(
            "SELECT created_at, cancelled FROM import_batches WHERE id = ?1",
            params![batch_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    let Some((created_at, cancelled_int)) = batch_row else {
        return Ok(None);
    };

    let mut stmt = db.conn().prepare(
        "SELECT j.id, j.item_id, i.original_name, i.kind, i.size_bytes,
                j.state, j.attempts, i.status_note, j.safe_error_code
         FROM jobs j
         JOIN items i ON i.id = j.item_id
         WHERE j.batch_id = ?1
         ORDER BY j.created_at ASC, j.id ASC",
    )?;

    let rows = stmt.query_map(params![batch_id], |row| {
        let kind_str: String = row.get(3)?;
        let size_i64: i64 = row.get(4)?;
        let state_str: String = row.get(5)?;
        Ok(JobItemSnapshot {
            job_id: row.get(0)?,
            item_id: row.get(1)?,
            name: row.get(2)?,
            kind: ItemKind::parse(&kind_str).unwrap_or(ItemKind::Text),
            size_bytes: u64::try_from(size_i64).unwrap_or(0),
            state: ItemStatus::parse(&state_str).unwrap_or(ItemStatus::Failed),
            attempts: row.get(6)?,
            detail: row.get(7)?,
            safe_error_code: row.get(8)?,
        })
    })?;

    let mut items = Vec::new();
    let mut queued_count = 0u64;
    let mut processing_count = 0u64;
    let mut ready_count = 0u64;
    let mut partial_count = 0u64;
    let mut failed_count = 0u64;
    let mut cancelled_count = 0u64;

    for row in rows {
        let item = row?;
        match item.state {
            ItemStatus::Queued => queued_count += 1,
            ItemStatus::Processing => processing_count += 1,
            ItemStatus::Ready => ready_count += 1,
            ItemStatus::Partial => partial_count += 1,
            ItemStatus::Failed => failed_count += 1,
            ItemStatus::Cancelled => cancelled_count += 1,
        }
        items.push(item);
    }

    Ok(Some(BatchProgressSnapshot {
        batch_id: batch_id.to_string(),
        created_at,
        cancelled: cancelled_int != 0,
        total_count: items.len() as u64,
        queued_count,
        processing_count,
        ready_count,
        partial_count,
        failed_count,
        cancelled_count,
        items,
    }))
}

pub fn list_recent_batches(db: &Database, limit: u32) -> AppResult<Vec<BatchProgressSnapshot>> {
    let cap = i64::from(limit.min(50));
    let mut stmt = db
        .conn()
        .prepare("SELECT id FROM import_batches ORDER BY created_at DESC LIMIT ?1")?;
    let ids = stmt
        .query_map(params![cap], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(snap) = get_batch_progress(db, &id)? {
            out.push(snap);
        }
    }
    Ok(out)
}

pub fn get_settings(db: &Database) -> AppResult<AppSettings> {
    let raw_opt: Option<String> = db
        .conn()
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![SETTINGS_KEY_V1],
            |row| row.get(0),
        )
        .optional()?;

    match raw_opt {
        Some(raw) => serde_json::from_str(&raw)
            .map_err(|_| AppError::Internal("Corrupted persisted settings JSON".to_string())),
        None => Ok(AppSettings::default()),
    }
}

pub fn save_settings(db: &mut Database, settings: &AppSettings) -> AppResult<()> {
    let json = serde_json::to_string(settings)
        .map_err(|_| AppError::Internal("Failed to serialize settings".to_string()))?;
    let now = utc_now_rfc3339();
    db.conn().execute(
        "INSERT INTO settings (key, value_json, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET
            value_json = excluded.value_json,
            updated_at = excluded.updated_at",
        params![SETTINGS_KEY_V1, json, now],
    )?;
    Ok(())
}

pub fn get_storage_summary(db: &Database) -> AppResult<StorageSummary> {
    let (item_count, managed_file_count, total_size): (i64, i64, i64) = db.conn().query_row(
        "SELECT
            COUNT(1),
            SUM(CASE WHEN managed_relpath IS NOT NULL THEN 1 ELSE 0 END),
            COALESCE(SUM(size_bytes), 0)
         FROM items",
        [],
        |row| {
            Ok((
                row.get(0)?,
                row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                row.get(2)?,
            ))
        },
    )?;

    let mut stmt = db
        .conn()
        .prepare("SELECT category_id, COUNT(1) FROM items GROUP BY category_id")?;
    let cat_rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    let mut category_counts = BTreeMap::new();
    for row in cat_rows {
        let (cat_id, count) = row?;
        category_counts.insert(cat_id, u64::try_from(count).unwrap_or(0));
    }

    Ok(StorageSummary {
        item_count: u64::try_from(item_count).unwrap_or(0),
        managed_file_count: u64::try_from(managed_file_count).unwrap_or(0),
        total_size_bytes: u64::try_from(total_size).unwrap_or(0),
        fts5_available: db.fts5_available()?,
        schema_version: db.schema_version()?,
        category_counts,
    })
}
