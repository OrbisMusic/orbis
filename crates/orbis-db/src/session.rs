use crate::OrbisStore;
use crate::Result;
use crate::user_state::SyncedState;
use orbis_types::{COUNTED_PLAY_PCT, PersistedSession};
use rusqlite::{Connection, OptionalExtension, params};

impl OrbisStore {
    /// A read error is returned, not taken for "no session": the first save would then wipe likes and playlists.
    pub fn load_session(&self, track_ids: &[String]) -> Result<PersistedSession> {
        let raw: Option<String> = self.conn.query_row("SELECT val FROM kv_state WHERE key = 'session_v1'", [], |r| r.get(0)).optional()?;
        // An unreadable blob is kept by the first save of the run (`exec_save_session`).
        let Some(mut s) = raw.and_then(|json| serde_json::from_str::<PersistedSession>(&json).ok()) else {
            return Ok(PersistedSession::default_for(track_ids));
        };
        if s.play_counts.is_empty() {
            for h in s.play_history.iter().filter(|h| h.played_pct >= COUNTED_PLAY_PCT) {
                *s.play_counts.entry(h.track_id.clone()).or_default() += 1;
            }
        }
        s.volume = s.volume.min(100);
        s.dsp = s.dsp.sanitized();
        if !s.elapsed.is_finite() || s.elapsed < 0.0 {
            s.elapsed = 0.0;
        }
        Ok(s)
    }
}

/// Writes the session blob and its table mirror; `synced` is what the tables held after the writer's last save.
/// True when the mirror (likes, ratings, play counts, playlists) changed, which listings filter and sort on.
pub(crate) fn exec_save_session(conn: &Connection, session: &PersistedSession, synced: &mut Option<SyncedState>) -> Result<bool> {
    // One transaction: the blob (still the authority) and its table mirror never disagree after a crash.
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    // On an error the cache stays empty and the next save reloads it from the committed rows.
    let last = match synced.take() {
        Some(last) => last,
        None => {
            // First save of the run: keep an unreadable blob so this save cannot destroy it irrecoverably.
            let old: Option<String> = tx.query_row("SELECT val FROM kv_state WHERE key = 'session_v1'", [], |r| r.get(0)).optional()?;
            if let Some(bad) = old.filter(|j| serde_json::from_str::<PersistedSession>(j).is_err()) {
                tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1_bad', ?1)", params![bad])?;
            }
            crate::user_state::load_synced(&tx)?
        }
    };
    let json = serde_json::to_string(session)?;
    tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1', ?1)", params![json])?;
    let next = crate::user_state::sync_user_state(&tx, session, &last)?;
    tx.commit()?;
    let mirrored = next.is_some();
    *synced = Some(next.unwrap_or(last));
    Ok(mirrored)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orbis_types::{PlayHistoryEntry, StoreWrite};

    #[test]
    fn old_session_without_mix_fields_loads_empty() {
        let s: PersistedSession = serde_json::from_str("{}").unwrap();
        assert!(s.hidden_mix_keys.is_empty() && s.mix_nonces.is_empty());
    }

    #[test]
    fn play_counts_are_seeded_once_from_history() {
        let dir = std::env::temp_dir().join(format!("orbis-plays-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::OrbisDb::open(&dir.join("db.sqlite")).unwrap();
        let st = OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap();
        let save = |s: &PersistedSession| db.store(StoreWrite::Session(Box::new(s.clone()))).unwrap();
        let entry = |pct: u8| PlayHistoryEntry { id: 0, track_id: "t".into(), played_at_unix: 1, played_pct: pct, duration: 1.0 };
        let mut s = PersistedSession { play_history: vec![entry(100), entry(31), entry(10)], ..Default::default() };
        save(&s);
        assert_eq!(st.load_session(&[]).unwrap().play_counts.get("t"), Some(&2), "only listens past the threshold count");
        s.play_counts.insert("t".into(), 40);
        save(&s);
        assert_eq!(st.load_session(&[]).unwrap().play_counts.get("t"), Some(&40), "existing counts are not re-seeded");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
