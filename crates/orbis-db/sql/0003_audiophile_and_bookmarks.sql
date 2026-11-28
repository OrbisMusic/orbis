CREATE TABLE IF NOT EXISTS lens_bookmarks (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    criteria_json TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS track_tags (
    track_id TEXT NOT NULL,
    tag TEXT NOT NULL,
    PRIMARY KEY (track_id, tag)
);

CREATE TABLE IF NOT EXISTS user_tag_defs (
    name TEXT PRIMARY KEY COLLATE NOCASE,
    color_hex INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS device_profiles (
    device_name TEXT PRIMARY KEY,
    payload TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_track_tags_tag ON track_tags(tag);
CREATE INDEX IF NOT EXISTS idx_track_tags_track ON track_tags(track_id);

-- gear profiles are built-in only; the table was never written.
DROP TABLE IF EXISTS gear_profiles;
