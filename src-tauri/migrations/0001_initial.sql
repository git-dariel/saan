-- Migration 0001: Initial core schema, built-in categories, indexes, and FTS5 table.

CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS categories (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    is_builtin INTEGER NOT NULL CHECK (is_builtin IN (0, 1))
);

INSERT OR IGNORE INTO categories (id, label, is_builtin) VALUES
    ('receipts', 'Receipts & Warranty', 1),
    ('documents', 'Documents', 1),
    ('study', 'Study & Reference', 1),
    ('housing', 'Housing & Listings', 1),
    ('notes', 'Notes', 1),
    ('links', 'Saved Links', 1),
    ('uncategorized', 'Uncategorized', 1);

CREATE TABLE IF NOT EXISTS items (
    id TEXT PRIMARY KEY,
    display_title TEXT NOT NULL,
    original_name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('image', 'pdf', 'docx', 'text', 'note', 'url')),
    mime_type TEXT NOT NULL,
    managed_relpath TEXT,
    size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
    sha256 TEXT,
    source_label TEXT,
    imported_at TEXT NOT NULL,
    original_modified_at TEXT,
    category_id TEXT NOT NULL REFERENCES categories(id),
    category_override INTEGER NOT NULL DEFAULT 0 CHECK (category_override IN (0, 1)),
    title_override INTEGER NOT NULL DEFAULT 0 CHECK (title_override IN (0, 1)),
    status TEXT NOT NULL CHECK (status IN ('queued', 'processing', 'ready', 'partial', 'failed', 'cancelled')),
    status_note TEXT,
    diagnostic_code TEXT,
    extracted_text TEXT NOT NULL DEFAULT '',
    extraction_version INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_items_status ON items(status);
CREATE INDEX IF NOT EXISTS idx_items_category_id ON items(category_id);
CREATE INDEX IF NOT EXISTS idx_items_kind ON items(kind);
CREATE INDEX IF NOT EXISTS idx_items_imported_at ON items(imported_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS idx_items_sha256_unique
    ON items(sha256)
    WHERE sha256 IS NOT NULL;

CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    normalized_label TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS item_tags (
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    origin TEXT NOT NULL CHECK (origin IN ('rule', 'manual')),
    PRIMARY KEY (item_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_item_tags_tag_id ON item_tags(tag_id);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    job_type TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('queued', 'processing', 'ready', 'partial', 'failed', 'cancelled')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    progress_count INTEGER,
    progress_total INTEGER,
    safe_error_code TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_jobs_state ON jobs(state);
CREATE INDEX IF NOT EXISTS idx_jobs_item_id ON jobs(item_id);

CREATE TABLE IF NOT EXISTS extraction_metadata (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    field TEXT NOT NULL,
    value TEXT NOT NULL,
    source_range TEXT,
    rule_id TEXT,
    user_confirmed INTEGER NOT NULL DEFAULT 0 CHECK (user_confirmed IN (0, 1))
);

CREATE INDEX IF NOT EXISTS idx_extraction_metadata_item_id ON extraction_metadata(item_id);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
    item_id UNINDEXED,
    display_title,
    original_name,
    extracted_text,
    tags_text,
    category_label,
    tokenize = 'unicode61'
);
