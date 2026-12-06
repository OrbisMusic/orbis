//! Likes, ratings, play counts and playlists mirrored from the session into tables, so catalog queries can filter
//! and sort on them. The session blob stays the authority (and is still written in full, for safe downgrades).

use crate::Result;
use orbis_types::PersistedSession;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) const SCHEMA: &str = "\
    CREATE TABLE IF NOT EXISTS likes (track_id TEXT PRIMARY KEY, liked_at INTEGER NOT NULL); \
    CREATE TABLE IF NOT EXISTS ratings (key TEXT PRIMARY KEY, value INTEGER NOT NULL); \
    CREATE TABLE IF NOT EXISTS play_counts (track_id TEXT PRIMARY KEY, n INTEGER NOT NULL); \
    CREATE TABLE IF NOT EXISTS playlists (key TEXT PRIMARY KEY, name TEXT NOT NULL, smart_json TEXT); \
    CREATE TABLE IF NOT EXISTS playlist_items (playlist_key TEXT NOT NULL, slot INTEGER NOT NULL, track_id TEXT NOT NULL, \
      PRIMARY KEY (playlist_key, slot));";

/// What the tables hold after the last committed sync. Loaded from the tables (and two stored hashes) on the first
/// save of a run, so every later save writes only what changed: no full-table pass on the UI thread.
pub(crate) struct SyncedState {
    likes: u64,
    playlists: u64,
    ratings: BTreeMap<String, u8>,
    plays: BTreeMap<String, u32>,
}

fn hash_of(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

fn playlists_hash(s: &PersistedSession) -> u64 {
    hash_of(&s.playlists.iter().map(|p| (&p.key, &p.name, &p.songs, serde_json::to_string(&p.smart).ok())).collect::<Vec<_>>())
}

/// One read per run (ratings and play counts are a few hundred thousand rows at most).
pub(crate) fn load_synced(conn: &Connection) -> Result<SyncedState> {
    let hashes: Option<String> = conn.query_row("SELECT val FROM kv_state WHERE key = 'user_state_hashes'", [], |r| r.get(0)).optional()?;
    let (likes, playlists) = hashes.and_then(|h| h.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((0, 0));
    let ratings = conn.prepare("SELECT key, value FROM ratings")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let plays = conn.prepare("SELECT track_id, n FROM play_counts")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(SyncedState { likes, playlists, ratings, plays })
}

/// Writes what changed since `last` inside the caller's transaction and returns the state to keep once it commits
/// (`None` when nothing changed).
pub(crate) fn sync_user_state(tx: &Connection, s: &PersistedSession, last: &SyncedState) -> Result<Option<SyncedState>> {
    let (likes, playlists) = (hash_of(&s.liked), playlists_hash(s));
    let (ratings_changed, plays_changed) = (last.ratings != s.ratings, last.plays != s.play_counts);
    if likes == last.likes && playlists == last.playlists && !ratings_changed && !plays_changed {
        return Ok(None);
    }
    if likes != last.likes {
        // Only the difference is written: liking one track of a hundred thousand is one insert, not a table rewrite.
        tx.execute("DELETE FROM likes WHERE track_id NOT IN (SELECT value FROM json_each(?1))", [serde_json::to_string(&s.liked)?])?;
        let base: i64 = tx.query_row("SELECT COALESCE(MAX(liked_at) + 1, 0) FROM likes", [], |r| r.get(0))?;
        let mut ins = tx.prepare_cached("INSERT OR IGNORE INTO likes (track_id, liked_at) VALUES (?1, ?2)")?;
        for (i, id) in s.liked.iter().enumerate() {
            ins.execute(params![id, base + i as i64])?;
        }
    }
    if playlists != last.playlists {
        // shortcut: a changed playlist set is rewritten whole; per-playlist diffing when playlists reach tens of thousands of songs.
        tx.execute("DELETE FROM playlist_items", [])?;
        tx.execute("DELETE FROM playlists", [])?;
        let mut pl = tx.prepare_cached("INSERT OR REPLACE INTO playlists (key, name, smart_json) VALUES (?1, ?2, ?3)")?;
        let mut item = tx.prepare_cached("INSERT OR REPLACE INTO playlist_items (playlist_key, slot, track_id) VALUES (?1, ?2, ?3)")?;
        for p in &s.playlists {
            pl.execute(params![p.key, p.name, p.smart.as_ref().map(serde_json::to_string).transpose()?])?;
            for (slot, id) in p.songs.iter().enumerate() {
                item.execute(params![p.key, slot as i64, id])?;
            }
        }
    }
    if likes != last.likes || playlists != last.playlists {
        tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('user_state_hashes', ?1)", params![format!("{likes},{playlists}")])?;
    }
    if ratings_changed {
        let mut up = tx.prepare_cached("INSERT OR REPLACE INTO ratings (key, value) VALUES (?1, ?2)")?;
        let mut del = tx.prepare_cached("DELETE FROM ratings WHERE key = ?1")?;
        let mut mirror = tx.prepare_cached("UPDATE tracks SET rating = ?2 WHERE id = ?1 AND rating != ?2")?;
        for (k, v) in s.ratings.iter().filter(|(k, v)| last.ratings.get(*k) != Some(v)) {
            up.execute(params![k, v])?;
            if let Some(id) = k.strip_prefix("t:") {
                mirror.execute(params![id, v])?;
            }
        }
        for k in last.ratings.keys().filter(|k| !s.ratings.contains_key(*k)) {
            del.execute([k])?;
            if let Some(id) = k.strip_prefix("t:") {
                mirror.execute(params![id, 0])?;
            }
        }
    }
    if plays_changed {
        let mut up = tx.prepare_cached("INSERT OR REPLACE INTO play_counts (track_id, n) VALUES (?1, ?2)")?;
        let mut del = tx.prepare_cached("DELETE FROM play_counts WHERE track_id = ?1")?;
        let mut mirror = tx.prepare_cached("UPDATE tracks SET play_count = ?2 WHERE id = ?1 AND play_count != ?2")?;
        for (id, n) in s.play_counts.iter().filter(|(id, n)| last.plays.get(*id) != Some(n)) {
            up.execute(params![id, n])?;
            mirror.execute(params![id, n])?;
        }
        for id in last.plays.keys().filter(|id| !s.play_counts.contains_key(*id)) {
            del.execute([id])?;
            mirror.execute(params![id, 0])?;
        }
    }
    Ok(Some(SyncedState {
        likes,
        playlists,
        ratings: if ratings_changed { s.ratings.clone() } else { last.ratings.clone() },
        plays: if plays_changed { s.play_counts.clone() } else { last.plays.clone() },
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::testing::RawWriter as Writer;
    use orbis_types::PersistedSession;
    use orbis_types::{Playlist, StoreWrite, Track};
    use rusqlite::Connection;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            album: "A".into(),
            artist: "X".into(),
            genre: "Jazz".into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn setup(tag: &str) -> (Writer, std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("orbis-user-state-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut store = Writer::open(&dir.join("db.sqlite"));
        store.store(StoreWrite::UserTracks(vec![track("a"), track("b")])).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        (store, dir, conn)
    }

    fn rows(conn: &Connection, sql: &str) -> Vec<String> {
        conn.prepare(sql).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect()
    }

    fn session() -> PersistedSession {
        let mut s = PersistedSession { liked: vec!["b".into(), "a".into()], ..Default::default() };
        s.ratings.insert("t:a".into(), 4);
        s.ratings.insert("al:x".into(), 5);
        s.play_counts.insert("a".into(), 3);
        s.playlists = vec![Playlist { key: "p".into(), name: "P".into(), songs: vec!["a".into(), "b".into()], smart: None }];
        s
    }

    #[test]
    fn save_session_mirrors_user_state() {
        let (mut store, dir, conn) = setup("mirror");
        store.store(StoreWrite::Session(Box::new(session()))).unwrap();
        assert_eq!(rows(&conn, "SELECT track_id || ':' || liked_at FROM likes ORDER BY liked_at"), ["b:0", "a:1"]);
        assert_eq!(rows(&conn, "SELECT key || '=' || value FROM ratings ORDER BY key"), ["al:x=5", "t:a=4"]);
        assert_eq!(rows(&conn, "SELECT track_id || '=' || n FROM play_counts"), ["a=3"]);
        assert_eq!(rows(&conn, "SELECT track_id FROM playlist_items WHERE playlist_key = 'p' ORDER BY slot"), ["a", "b"]);
        assert_eq!(rows(&conn, "SELECT id || ':' || rating || ':' || play_count FROM tracks ORDER BY id"), ["a:4:3", "b:0:0"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlist_duplicates_keep_slots() {
        let (mut store, dir, conn) = setup("dupes");
        let mut s = session();
        s.playlists[0].songs = vec!["a".into(), "b".into(), "a".into()];
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        assert_eq!(rows(&conn, "SELECT slot || track_id FROM playlist_items ORDER BY slot"), ["0a", "1b", "2a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unchanged_save_writes_nothing_but_the_blob() {
        let (mut store, dir, _conn) = setup("unchanged");
        let s = session();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        let before = store.conn.total_changes();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        assert_eq!(store.conn.total_changes() - before, 1, "only the session blob row");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_count_diff_only_touches_changed() {
        let (mut store, dir, conn) = setup("plays");
        let mut s = session();
        s.play_counts.insert("b".into(), 1);
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        *s.play_counts.get_mut("b").unwrap() += 1;
        let before = store.conn.total_changes();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        // blob + play_counts row + tracks.play_count for "b"
        assert_eq!(store.conn.total_changes() - before, 3);
        assert_eq!(rows(&conn, "SELECT id || ':' || play_count FROM tracks ORDER BY id"), ["a:3", "b:2"]);
        s.play_counts.remove("a");
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        assert_eq!(rows(&conn, "SELECT track_id FROM play_counts"), ["b"]);
        assert_eq!(rows(&conn, "SELECT id || ':' || play_count FROM tracks ORDER BY id"), ["a:0", "b:2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rating_change_touches_only_changed_rows() {
        let (mut store, dir, conn) = setup("rating-diff");
        let mut s = session();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        s.ratings.insert("t:b".into(), 2);
        let before = store.conn.total_changes();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        assert_eq!(store.conn.total_changes() - before, 3, "blob + ratings row + tracks.rating of b");
        s.ratings.insert("al:y".into(), 1);
        let before = store.conn.total_changes();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        assert_eq!(store.conn.total_changes() - before, 2, "an album rating touches no track row");
        assert_eq!(rows(&conn, "SELECT id || ':' || rating FROM tracks ORDER BY id"), ["a:4", "b:2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn first_save_after_reopen_writes_only_the_blob() {
        let (mut store, dir, _conn) = setup("reopen");
        let s = session();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        drop(store);
        let mut store = Writer::open(&dir.join("db.sqlite"));
        let before = store.conn.total_changes();
        store.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        assert_eq!(store.conn.total_changes() - before, 1, "only the blob: the mirror already matches the tables");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
