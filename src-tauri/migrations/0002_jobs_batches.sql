-- Migration 0002: Durable import batches and batch-linked background jobs.

CREATE TABLE IF NOT EXISTS import_batches (
    id TEXT PRIMARY KEY,
    total_items INTEGER NOT NULL CHECK (total_items >= 0),
    created_at TEXT NOT NULL,
    cancelled INTEGER NOT NULL DEFAULT 0 CHECK (cancelled IN (0, 1))
);

ALTER TABLE jobs ADD COLUMN batch_id TEXT REFERENCES import_batches(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_jobs_batch_id ON jobs(batch_id);
CREATE INDEX IF NOT EXISTS idx_jobs_state_created ON jobs(state, created_at ASC);
