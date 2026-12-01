//! Likes, ratings, play counts and playlists mirrored from the session into tables, so catalog queries can filter
//! and sort on them. The session blob stays the authority (and is still written in full, for safe downgrades).

use crate::session::PersistedSession;
use anyhow::Result;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(crate) const SCHEMA: &str = "\
    CREATE TABLE IF NOT EXISTS likes (track_id TEXT PRIMARY KEY, liked_at INTEGER NOT NULL); \
    CREATE TABLE IF NOT EXISTS ratings (key TEXT PRIMARY KEY, value INTEGER NOT NULL); \
    CREATE TABLE IF NOT EXISTS play_counts (track_id TEXT PRIMARY KEY, n INTEGER NOT NULL); \
    CREATE TABLE IF NOT EXISTS playlists (key TEXT PRIMARY KEY, name TEXT NOT NULL, smart_json TEXT); \
    CREATE TABLE IF NOT EXISTS playlist_items (playlist_key TEXT NOT NULL, slot INTEGER NOT NULL, track_id TEXT NOT NULL, \
      PRIMARY KEY (playlist_key, slot));";

/// What the tables hold after the last committed sync: hashes of the small collections, a copy of the play counts
/// (they grow with the library, so only changed entries are written).
#[derive(Default)]
pub(crate) struct SyncedState {
    likes: Option<u64>,
    ratings: Option<u64>,
    playlists: Option<u64>,
    plays: Option<HashMap<String, u32>>,
}

fn hash_of(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Writes what changed since `last` inside the caller's transaction and returns the state to keep once it commits.
pub(crate) fn sync_user_state(tx: &Connection, s: &PersistedSession, last: &SyncedState) -> Result<SyncedState> {
    let (likes, ratings) = (hash_of(&s.liked), hash_of(&s.ratings));
    let playlists = hash_of(&s.playlists.iter().map(|p| (&p.key, &p.name, &p.songs, serde_json::to_string(&p.smart).ok())).collect::<Vec<_>>());
    if last.likes != Some(likes) {
        tx.execute("DELETE FROM likes", [])?;
        let mut ins = tx.prepare_cached("INSERT OR REPLACE INTO likes (track_id, liked_at) VALUES (?1, ?2)")?;
        for (i, id) in s.liked.iter().enumerate() {
            ins.execute(params![id, i as i64])?;
        }
    }
    if last.ratings != Some(ratings) {
        tx.execute("DELETE FROM ratings", [])?;
        let mut ins = tx.prepare_cached("INSERT INTO ratings (key, value) VALUES (?1, ?2)")?;
        for (k, v) in &s.ratings {
            ins.execute(params![k, v])?;
        }
        tx.execute(
            "UPDATE tracks SET rating = COALESCE((SELECT value FROM ratings WHERE key = 't:' || tracks.id), 0) \
             WHERE rating != COALESCE((SELECT value FROM ratings WHERE key = 't:' || tracks.id), 0)",
            [],
        )?;
    }
    if last.playlists != Some(playlists) {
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
    let plays: HashMap<String, u32> = s.play_counts.iter().map(|(k, v)| (k.clone(), *v)).collect();
    if last.plays.as_ref() != Some(&plays) {
        let empty = HashMap::new();
        let before = last.plays.as_ref().unwrap_or(&empty);
        if last.plays.is_none() {
            // First sync of this process: the table may hold another run's counts.
            tx.execute("DELETE FROM play_counts", [])?;
            tx.execute("UPDATE tracks SET play_count = 0 WHERE play_count != 0", [])?;
        }
        let mut up = tx.prepare_cached("INSERT OR REPLACE INTO play_counts (track_id, n) VALUES (?1, ?2)")?;
        let mut del = tx.prepare_cached("DELETE FROM play_counts WHERE track_id = ?1")?;
        let mut mirror = tx.prepare_cached("UPDATE tracks SET play_count = ?2 WHERE id = ?1 AND play_count != ?2")?;
        for (id, n) in plays.iter().filter(|(id, n)| before.get(*id) != Some(n)) {
            up.execute(params![id, n])?;
            mirror.execute(params![id, n])?;
        }
        for id in before.keys().filter(|id| !plays.contains_key(*id)) {
            del.execute([id])?;
            mirror.execute(params![id, 0])?;
        }
    }
    Ok(SyncedState { likes: Some(likes), ratings: Some(ratings), playlists: Some(playlists), plays: Some(plays) })
}

#[cfg(test)]
mod tests {
    use crate::OrbisStore;
    use crate::session::PersistedSession;
    use orbis_types::{Playlist, Track};
    use rusqlite::Connection;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(), title: id.into(), album: "A".into(), artist: "X".into(), genre: "Jazz".into(), duration: 1.0,
            sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: Vec::new(),
            cover_path: None, audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn setup(tag: &str) -> (OrbisStore, std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("orbis-user-state-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
        store.save_user_tracks(&[track("a"), track("b")]).unwrap();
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
        let (store, dir, conn) = setup("mirror");
        store.save_session(&session()).unwrap();
        assert_eq!(rows(&conn, "SELECT track_id || ':' || liked_at FROM likes ORDER BY liked_at"), ["b:0", "a:1"]);
        assert_eq!(rows(&conn, "SELECT key || '=' || value FROM ratings ORDER BY key"), ["al:x=5", "t:a=4"]);
        assert_eq!(rows(&conn, "SELECT track_id || '=' || n FROM play_counts"), ["a=3"]);
        assert_eq!(rows(&conn, "SELECT track_id FROM playlist_items WHERE playlist_key = 'p' ORDER BY slot"), ["a", "b"]);
        assert_eq!(rows(&conn, "SELECT id || ':' || rating || ':' || play_count FROM tracks ORDER BY id"), ["a:4:3", "b:0:0"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlist_duplicates_keep_slots() {
        let (store, dir, conn) = setup("dupes");
        let mut s = session();
        s.playlists[0].songs = vec!["a".into(), "b".into(), "a".into()];
        store.save_session(&s).unwrap();
        assert_eq!(rows(&conn, "SELECT slot || track_id FROM playlist_items ORDER BY slot"), ["0a", "1b", "2a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unchanged_save_writes_nothing_but_the_blob() {
        let (store, dir, _conn) = setup("unchanged");
        let s = session();
        store.save_session(&s).unwrap();
        let before = store.conn.total_changes();
        store.save_session(&s).unwrap();
        assert_eq!(store.conn.total_changes() - before, 1, "only the session blob row");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_count_diff_only_touches_changed() {
        let (store, dir, conn) = setup("plays");
        let mut s = session();
        s.play_counts.insert("b".into(), 1);
        store.save_session(&s).unwrap();
        *s.play_counts.get_mut("b").unwrap() += 1;
        let before = store.conn.total_changes();
        store.save_session(&s).unwrap();
        // blob + play_counts row + tracks.play_count for "b"
        assert_eq!(store.conn.total_changes() - before, 3);
        assert_eq!(rows(&conn, "SELECT id || ':' || play_count FROM tracks ORDER BY id"), ["a:3", "b:2"]);
        s.play_counts.remove("a");
        store.save_session(&s).unwrap();
        assert_eq!(rows(&conn, "SELECT track_id FROM play_counts"), ["b"]);
        assert_eq!(rows(&conn, "SELECT id || ':' || play_count FROM tracks ORDER BY id"), ["a:0", "b:2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
