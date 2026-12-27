-- Kotozumi v1.1.0 — portable sync identifiers, tombstones and metadata columns.
-- All statements are additive so existing v1.0.0 databases upgrade without data loss.

ALTER TABLE vns ADD COLUMN vn_uuid TEXT;
ALTER TABLE vns ADD COLUMN reading_status TEXT NOT NULL DEFAULT 'reading';
ALTER TABLE vns ADD COLUMN cover_remote_url TEXT;
ALTER TABLE vns ADD COLUMN notes TEXT;
ALTER TABLE vns ADD COLUMN updated_at TEXT;
ALTER TABLE vns ADD COLUMN deleted_at TEXT;

UPDATE vns
SET updated_at = COALESCE(last_played_at, last_jiten_sync_at, created_at)
WHERE updated_at IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_vns_uuid
    ON vns (vn_uuid)
    WHERE vn_uuid IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_vns_deleted_at
    ON vns (deleted_at);

ALTER TABLE reading_sessions ADD COLUMN session_uuid TEXT;
ALTER TABLE reading_sessions ADD COLUMN device_id TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_reading_sessions_uuid
    ON reading_sessions (session_uuid)
    WHERE session_uuid IS NOT NULL;

ALTER TABLE known_words ADD COLUMN deleted_at TEXT;

CREATE INDEX IF NOT EXISTS idx_known_words_deleted
    ON known_words (deleted_at);

PRAGMA user_version = 3;
