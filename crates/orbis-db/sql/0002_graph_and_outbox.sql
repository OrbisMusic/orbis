CREATE TABLE IF NOT EXISTS tracks (
    -- The row number (= rowid) is never reused: the play queue and the search index key on it.
    track_row INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    album TEXT NOT NULL,
    artist TEXT NOT NULL,
    genre TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    duration REAL NOT NULL,
    sample_rate INTEGER NOT NULL,
    bit_depth INTEGER NOT NULL,
    format TEXT NOT NULL,
    is_lossy INTEGER NOT NULL DEFAULT 0,
    is_dsd INTEGER NOT NULL DEFAULT 0,
    cluster_key TEXT NOT NULL,
    edition_label TEXT NOT NULL,
    curation_state TEXT NOT NULL DEFAULT 'standard',
    is_online INTEGER NOT NULL DEFAULT 1,
    fingerprint_blake3 TEXT NOT NULL DEFAULT '',
    audio_path TEXT NOT NULL,
    cover_path TEXT,
    lufs REAL,
    true_peak_dbtp REAL,
    lra REAL,
    search_seq INTEGER NOT NULL DEFAULT 0
);

-- The wide analysis blobs live apart from `tracks`: inline they pushed every hot column of a 1M-row table onto overflow pages.
CREATE TABLE IF NOT EXISTS track_analysis (
    track_id TEXT PRIMARY KEY,
    waveform_json TEXT NOT NULL DEFAULT '[]',
    mel_json TEXT NOT NULL DEFAULT '[]'
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS works (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    composer TEXT NOT NULL,
    catalog_no TEXT
);

CREATE TABLE IF NOT EXISTS movements (
    work_id TEXT NOT NULL,
    idx INTEGER NOT NULL,
    title TEXT NOT NULL,
    track_id TEXT NOT NULL,
    PRIMARY KEY (work_id, track_id)
);

CREATE TABLE IF NOT EXISTS credits (
    track_id TEXT NOT NULL,
    person TEXT NOT NULL,
    role TEXT NOT NULL,
    PRIMARY KEY (track_id, person, role)
);

CREATE TABLE IF NOT EXISTS album_clusters (
    cluster_key TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    preferred_edition TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS remote_devices (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    revoked INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS search_outbox (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    entity_kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    title TEXT NOT NULL,
    subtitle TEXT NOT NULL,
    body TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tracks_cluster ON tracks(cluster_key);
CREATE INDEX IF NOT EXISTS idx_tracks_format ON tracks(format);
CREATE INDEX IF NOT EXISTS idx_tracks_curation ON tracks(curation_state);
CREATE INDEX IF NOT EXISTS idx_tracks_fingerprint ON tracks(fingerprint_blake3);
CREATE INDEX IF NOT EXISTS idx_tracks_seq ON tracks(search_seq);
