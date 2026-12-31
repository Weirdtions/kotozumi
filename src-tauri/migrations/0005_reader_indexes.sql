-- Cover state counts and source checks. The primary key still serves exact lookups.
CREATE INDEX idx_known_words_status ON known_words(deleted_at, state, source);
DROP INDEX idx_known_words_deleted;

-- The per-novel index cannot serve the Reader's cross-novel history.
-- SQLite includes the rowid (id) as the last key for equal timestamps.
CREATE INDEX idx_text_lines_recent ON text_lines(captured_at);
PRAGMA user_version = 5;
