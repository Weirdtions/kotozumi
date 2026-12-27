-- Kotozumi (言積み) — initial schema.
-- Timestamps are stored as RFC 3339 UTC TEXT (sortable, chrono-compatible).

-- ---------------------------------------------------------------------------
-- Library (Phase 1)
-- ---------------------------------------------------------------------------
CREATE TABLE vns (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    title               TEXT    NOT NULL,
    original_title      TEXT,
    exe_path            TEXT    NOT NULL,
    launch_args         TEXT,
    wine_prefix         TEXT,
    wine_binary         TEXT,
    cover_local_path    TEXT,
    jiten_deck_id       INTEGER UNIQUE,
    vndb_id             TEXT,
    total_chars_jiten   INTEGER,
    difficulty_score    REAL,
    coverage_pct        REAL,
    unique_coverage_pct REAL,
    last_jiten_sync_at  TEXT,
    last_played_at      TEXT,
    created_at          TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX idx_vns_coverage   ON vns (coverage_pct DESC);
CREATE INDEX idx_vns_difficulty ON vns (difficulty_score ASC);

-- ---------------------------------------------------------------------------
-- Reading sessions (Phase 1: process lifetime; Phase 2: AFK-aware telemetry)
-- ---------------------------------------------------------------------------
CREATE TABLE reading_sessions (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    vn_id          INTEGER NOT NULL REFERENCES vns (id) ON DELETE CASCADE,
    started_at     TEXT    NOT NULL,
    ended_at       TEXT,
    active_seconds INTEGER NOT NULL DEFAULT 0 CHECK (active_seconds >= 0),
    chars_read     INTEGER NOT NULL DEFAULT 0 CHECK (chars_read >= 0),
    lines_read     INTEGER NOT NULL DEFAULT 0 CHECK (lines_read >= 0)
);

CREATE INDEX idx_reading_sessions_vn_started ON reading_sessions (vn_id, started_at);

-- ---------------------------------------------------------------------------
-- Hooked text lines (Phase 2: WebSocket texthooker ingestion)
-- ---------------------------------------------------------------------------
CREATE TABLE text_lines (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id  INTEGER NOT NULL REFERENCES reading_sessions (id) ON DELETE CASCADE,
    vn_id       INTEGER NOT NULL REFERENCES vns (id) ON DELETE CASCADE,
    content     TEXT    NOT NULL,
    char_count  INTEGER NOT NULL DEFAULT 0 CHECK (char_count >= 0),
    captured_at TEXT    NOT NULL
);

CREATE INDEX idx_text_lines_session     ON text_lines (session_id);
CREATE INDEX idx_text_lines_vn_captured ON text_lines (vn_id, captured_at);

-- ---------------------------------------------------------------------------
-- Known vocabulary (Phase 3: AnkiConnect + Jiten sync)
-- ---------------------------------------------------------------------------
CREATE TABLE known_words (
    lemma      TEXT NOT NULL,
    reading    TEXT NOT NULL DEFAULT '',
    state      TEXT NOT NULL CHECK (state IN ('new', 'young', 'mature', 'mastered', 'blacklisted')),
    source     TEXT NOT NULL CHECK (source IN ('anki', 'jiten', 'manual')),
    updated_at TEXT NOT NULL,
    PRIMARY KEY (lemma, reading)
) WITHOUT ROWID;

-- ---------------------------------------------------------------------------
-- Non-sensitive preferences (secrets live in the OS keyring, never here)
-- ---------------------------------------------------------------------------
CREATE TABLE app_settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) WITHOUT ROWID;
