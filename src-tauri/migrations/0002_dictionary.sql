CREATE TABLE dict_sources (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    format TEXT NOT NULL,
    revision TEXT NOT NULL,
    entry_count INTEGER NOT NULL DEFAULT 0,
    imported_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE dict_entries (
    id INTEGER PRIMARY KEY,
    source_id INTEGER NOT NULL REFERENCES dict_sources(id) ON DELETE CASCADE,
    expression TEXT NOT NULL,
    reading TEXT NOT NULL,
    reading_key TEXT,
    pos_tags TEXT NOT NULL,
    score INTEGER NOT NULL DEFAULT 0,
    glosses TEXT NOT NULL
);
CREATE INDEX idx_dict_source ON dict_entries(source_id);
CREATE TABLE dict_lookup_index (
    term TEXT NOT NULL,
    entry_id INTEGER NOT NULL REFERENCES dict_entries(id) ON DELETE CASCADE,
    PRIMARY KEY(entry_id, term)
) WITHOUT ROWID;
CREATE INDEX idx_dict_lookup_term ON dict_lookup_index(term);
CREATE TABLE jiten_frequencies (
    word TEXT NOT NULL,
    reading TEXT NOT NULL,
    global_rank INTEGER,
    vn_rank INTEGER,
    PRIMARY KEY(word, reading)
) WITHOUT ROWID;
CREATE INDEX idx_jiten_freq_word ON jiten_frequencies(word);
