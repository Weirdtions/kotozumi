-- Machine-specific bindings are deliberately absent from portable profiles.
ALTER TABLE vns ADD COLUMN steam_app_id INTEGER;
ALTER TABLE vns ADD COLUMN launch_mode TEXT GENERATED ALWAYS AS (CASE WHEN steam_app_id IS NULL THEN 'direct' ELSE 'steam' END) VIRTUAL;
ALTER TABLE vns ADD COLUMN architecture TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE vns ADD COLUMN auto_hook INTEGER NOT NULL DEFAULT 1;
PRAGMA user_version = 4;
