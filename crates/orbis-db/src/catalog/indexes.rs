//! The indexes on `tracks` that catalog reads seek, each chosen for the statements it serves (plans checked in
//! `listing::plan_tests` and `listing::tests`).

use crate::Result;
use rusqlite::Connection;

/// `(name, columns after visible)` of the listing indexes; `_asc` / `_desc` serve that direction of the sort.
const SORT_INDEXES: [(&str, &str); 16] = [
    ("title_asc", "title_sort, lib_order"),
    ("title_desc", "title_sort, lib_order DESC"),
    ("duration_asc", "duration, lib_order"),
    ("duration_desc", "duration, lib_order DESC"),
    ("artist_asc", "artist_sort, album_sort, title_sort, lib_order"),
    ("artist_desc", "artist_sort, album_sort, title_sort, lib_order DESC"),
    ("album_asc", "album_sort, title_sort, lib_order"),
    ("album_desc", "album_sort, title_sort, lib_order DESC"),
    ("genre_asc", "genre_sort, title_sort, lib_order"),
    ("genre_desc", "genre_sort, title_sort, lib_order DESC"),
    ("format_asc", "lower(format), sample_rate DESC, bit_depth DESC, lib_order"),
    ("format_desc", "lower(format), sample_rate DESC, bit_depth DESC, lib_order DESC"),
    ("rating_asc", "(rating = 0), rating DESC, lib_order"),
    ("rating_desc", "(rating = 0), rating, lib_order"),
    ("plays_asc", "play_count DESC, lib_order"),
    ("plays_desc", "play_count, lib_order"),
];

/// Creates the catalog indexes (idempotent) and drops the ones no statement uses any more.
pub(super) fn ensure(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tracks_scan_order ON tracks(scan_order); \
         CREATE INDEX IF NOT EXISTS idx_tracks_artist_key ON tracks(artist_key); \
         CREATE INDEX IF NOT EXISTS idx_tracks_genre_resolved ON tracks(genre_resolved); \
         CREATE INDEX IF NOT EXISTS idx_tracks_lib_order ON tracks(visible, lib_order); \
         CREATE INDEX IF NOT EXISTS idx_tracks_year ON tracks(year, track_row, id); \
         CREATE INDEX IF NOT EXISTS idx_tracks_audio_path ON tracks(audio_path); \
         DROP INDEX IF EXISTS idx_tracks_lens; DROP INDEX IF EXISTS idx_tracks_lens_v2; \
         CREATE INDEX IF NOT EXISTS idx_tracks_lens_v3 ON tracks(id, genre, format, sample_rate, lra, dr_score, curation_state, is_online, musical_key, missing); \
         CREATE INDEX IF NOT EXISTS idx_cards_artist ON tracks(visible, artist_key, lib_order, album_key); \
         CREATE INDEX IF NOT EXISTS idx_cards_album ON tracks(visible, album_key, lib_order, has_album); \
         CREATE INDEX IF NOT EXISTS idx_cards_genre ON tracks(visible, genre_sort, lib_order, genre_resolved, has_album, album_key, id); \
         CREATE INDEX IF NOT EXISTS idx_credits_role ON credits(LOWER(role), track_id); \
         DROP INDEX IF EXISTS idx_tracks_album_key; DROP INDEX IF EXISTS idx_tracks_genre; DROP INDEX IF EXISTS idx_credits_person; \
         DROP INDEX IF EXISTS idx_track_tags_tag; DROP INDEX IF EXISTS idx_track_tags_track; \
         DROP INDEX IF EXISTS idx_tracks_format; DROP INDEX IF EXISTS idx_tracks_curation;",
    )?;
    // `idx_cards_*` hold every column a grid (`library_query::groups_from`) groups and counts, in "#" order per key: a
    // page re-groups from the index alone and a card's lead stops at the first cover. Album/artist pages and the Focus
    // genre counts read them too. Dropped: no statement uses them (`genre`, `credits.person`; tags compare `LOWER(tag)`).
    // `idx_tracks_audio_path` finds a file's other rows when display columns are recomputed (a relinked twin hides).
    // `idx_tracks_year` serves Orbit's same-decade candidates (`radio_reads`): seeks by `(year, row)` and reads the id
    // from the index alone. One more index to keep on every write, deliberately: a decade is a range, no other index helps.
    // One index per sort and direction (`library_query::sort_keys`), so keyset pages never sort: "#" ties stay
    // ascending when the column flips, which a backward scan of one index cannot give.
    for (name, cols) in SORT_INDEXES {
        conn.execute(&format!("CREATE INDEX IF NOT EXISTS idx_list_{name} ON tracks(visible, {cols})"), [])?;
    }
    Ok(())
}
