use std::path::Path;

use rusqlite::{params, Connection, Transaction};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::domain::error::{AppError, AppResult};

const MIGRATION_0001: &str = include_str!("../../migrations/0001_initial.sql");
const MIGRATION_0002: &str = include_str!("../../migrations/0002_jobs_batches.sql");

struct Migration {
    version: i64,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: MIGRATION_0001,
    },
    Migration {
        version: 2,
        sql: MIGRATION_0002,
    },
];

pub struct Database {
    conn: Connection,
}

impl Database {
    /// Opens (or creates) a local SQLite database at `path`, enforces foreign keys
    /// and WAL mode, verifies FTS5 support, and runs pending migrations transactionally.
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::initialize(conn, true)
    }

    /// Opens an in-memory SQLite database (used in fast unit tests).
    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::initialize(conn, false)
    }

    fn initialize(conn: Connection, enable_wal: bool) -> AppResult<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
        if enable_wal {
            conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        }

        if !verify_fts5_available(&conn)? {
            return Err(AppError::FtsUnavailable);
        }

        let mut db = Self { conn };
        db.run_migrations()?;
        Ok(db)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub fn schema_version(&self) -> AppResult<i64> {
        let version: Option<i64> =
            self.conn
                .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                    row.get(0)
                })?;
        Ok(version.unwrap_or(0))
    }

    pub fn fts5_available(&self) -> AppResult<bool> {
        verify_fts5_available(&self.conn)
    }

    fn run_migrations(&mut self) -> AppResult<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;

        let current_version = self.schema_version()?;
        for migration in MIGRATIONS {
            if migration.version > current_version {
                let tx = self.conn.transaction()?;
                tx.execute_batch(migration.sql)?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                    params![migration.version, utc_now_rfc3339()],
                )?;
                tx.commit()?;
            }
        }
        Ok(())
    }

    /// Rebuilds the entire `items_fts` index from canonical tables inside a single transaction.
    pub fn rebuild_fts_index(&mut self) -> AppResult<u64> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM items_fts", [])?;

        let item_ids: Vec<String> = {
            let mut stmt = tx.prepare("SELECT id FROM items")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row?);
            }
            ids
        };

        for id in &item_ids {
            sync_item_fts(&tx, id)?;
        }

        tx.commit()?;
        Ok(item_ids.len() as u64)
    }
}

pub fn verify_fts5_available(conn: &Connection) -> AppResult<bool> {
    let compiled: i64 = conn
        .query_row(
            "SELECT sqlite_compileoption_used('ENABLE_FTS5')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    if compiled == 1 {
        return Ok(true);
    }

    // Fallback check: attempt creating and dropping a temporary FTS5 table.
    let probe = conn.execute_batch(
        "CREATE VIRTUAL TABLE temp._fts5_probe USING fts5(content);
         DROP TABLE temp._fts5_probe;",
    );
    Ok(probe.is_ok())
}

pub fn sync_item_fts(tx: &Transaction<'_>, item_id: &str) -> AppResult<()> {
    tx.execute("DELETE FROM items_fts WHERE item_id = ?1", params![item_id])?;

    let row_opt: Option<(String, String, String, String)> = {
        let mut stmt = tx.prepare(
            "SELECT i.display_title, i.original_name, i.extracted_text, c.label
             FROM items i
             JOIN categories c ON c.id = i.category_id
             WHERE i.id = ?1",
        )?;
        let mut rows = stmt.query(params![item_id])?;
        if let Some(row) = rows.next()? {
            Some((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        } else {
            None
        }
    };

    if let Some((display_title, original_name, extracted_text, category_label)) = row_opt {
        let tags_text: String = {
            let mut stmt = tx.prepare(
                "SELECT t.label
                 FROM item_tags it
                 JOIN tags t ON t.id = it.tag_id
                 WHERE it.item_id = ?1
                 ORDER BY t.normalized_label ASC",
            )?;
            let rows = stmt.query_map(params![item_id], |row| row.get::<_, String>(0))?;
            let mut labels = Vec::new();
            for r in rows {
                labels.push(r?);
            }
            labels.join(" ")
        };

        tx.execute(
            "INSERT INTO items_fts (
                item_id, display_title, original_name, extracted_text, tags_text, category_label
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                item_id,
                display_title,
                original_name,
                extracted_text,
                tags_text,
                category_label
            ],
        )?;
    }

    Ok(())
}

pub fn delete_item_fts(tx: &Transaction<'_>, item_id: &str) -> AppResult<()> {
    tx.execute("DELETE FROM items_fts WHERE item_id = ?1", params![item_id])?;
    Ok(())
}

pub fn utc_now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}
