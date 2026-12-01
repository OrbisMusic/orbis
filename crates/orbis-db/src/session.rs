use crate::OrbisStore;
use anyhow::Result;
use orbis_types::{
    AiEngineConfig, ColorMode, DeckThemeId, DspConfig, LayoutSlots, ListenLaterItem, LocaleId,
    PlayHistoryEntry, Playlist, RadioStation, RepeatMode, VolumeMode,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedSession {
    /// Saved in their own row (`session_queue_v1`); still read from older blobs.
    #[serde(skip_serializing)]
    pub queue: Vec<String>,
    #[serde(skip_serializing)]
    pub base_queue: Vec<String>,
    pub slot: usize,
    pub elapsed: f64,
    pub source: String,
    /// `Mix::key` of the mix that filled the queue (older sessions stored an index, now ignored).
    #[serde(default)]
    pub mix_key: Option<String>,
    pub feature_index: usize,
    pub volume: u8,
    pub volume_mode: VolumeMode,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub orbit_radio: bool,
    pub liked: Vec<String>,
    #[serde(default)]
    pub saved_mix_keys: Vec<String>,
    /// Mixes the user hid from the hub.
    #[serde(default)]
    pub hidden_mix_keys: Vec<String>,
    /// Mix key -> refresh count; mixed into the mix seed so Refresh reshuffles.
    #[serde(default)]
    pub mix_nonces: std::collections::BTreeMap<String, u32>,
    pub playlists: Vec<Playlist>,
    pub play_history: Vec<PlayHistoryEntry>,
    pub listen_later: Vec<ListenLaterItem>,
    pub radio_stations: Vec<RadioStation>,
    #[serde(deserialize_with = "lenient_theme")]
    pub theme: DeckThemeId,
    pub color_mode: ColorMode,
    pub locale: LocaleId,
    pub slots: LayoutSlots,
    pub dsp: DspConfig,
    pub ai: AiEngineConfig,
    /// Audio Unit effect chain, with each plugin's saved parameter state.
    pub au_chain: orbis_types::AuChainConfig,
    #[serde(default)]
    pub recent_searches: Vec<String>,
    /// "t:<track id>" / "al:<album key>" / "ar:<artist key>" -> 1..=5 stars.
    #[serde(default)]
    pub ratings: std::collections::BTreeMap<String, u8>,
    /// Track id -> lifetime plays (listens that reached `COUNTED_PLAY_PCT`). `play_history` is capped, so this
    /// counts on its own; sessions saved before it existed are seeded once from their history.
    #[serde(default)]
    pub play_counts: std::collections::BTreeMap<String, u32>,
    #[serde(default)]
    pub bookmarks: Vec<orbis_types::Bookmark>,
    /// Folders scanned on import and watched for changes. Sessions saved before this field get ~/Music.
    pub library_folders: Vec<std::path::PathBuf>,
    /// Unix seconds when the last import scan started; files unchanged since then are not re-read.
    #[serde(default)]
    pub last_library_scan_unix: u64,
    /// Extra genre/credit separators beyond `;` (see `orbis_db::separators::SEPARATOR_CHOICES`).
    #[serde(default)]
    pub extra_separators: Vec<String>,
    /// Compositions: work key -> the recording key the user pinned as its reference performance.
    #[serde(default)]
    pub reference_recordings: std::collections::BTreeMap<String, String>,
    /// Compositions: keys of works the user marked as favourites.
    #[serde(default)]
    pub liked_works: Vec<String>,
    /// Track ids removed from the library (files kept); folder scans skip them.
    #[serde(default)]
    pub removed_tracks: Vec<String>,
    /// Seconds each visualizer preset runs before blending into the next.
    pub visualizer_secs: u16,
    /// The visualizer feature itself (player-bar button, shortcut). Off until the user turns it on.
    pub visualizer_enabled: bool,
    /// Visualizer presets starred by the user, as paths relative to the preset folder (`Group/name.milk`).
    pub visualizer_favorites: Vec<String>,
    /// Rotate only through `visualizer_favorites` (all installed presets when it is empty).
    pub visualizer_favorites_only: bool,
    /// A preset pinned on screen: no rotation while set.
    pub visualizer_locked: Option<String>,
}

/// A listen counts as a play once this much of the track was heard.
pub const COUNTED_PLAY_PCT: u8 = 30;

/// The OS music folder (~/Music), the first entry of a fresh library.
pub fn default_music_dir() -> Option<std::path::PathBuf> {
    dirs::audio_dir().or_else(|| dirs::home_dir().map(|h| h.join("Music")))
}

impl Default for PersistedSession { fn default() -> Self { Self::default_for(&[]) } }

impl PersistedSession {
    pub fn default_for(track_ids: &[String]) -> Self {
        let pick = |idx: usize| track_ids.get(idx).cloned();
        let after_dark: Vec<String> = [0, 3, 5].into_iter().filter_map(pick).collect();
        let deep_focus: Vec<String> = [2, 4].into_iter().filter_map(pick).collect();
        Self {
            queue: track_ids.to_vec(), base_queue: track_ids.to_vec(), slot: 0, elapsed: 0.0,
            source: "Your Shelf".into(), mix_key: None, feature_index: 0, volume: 72,
            volume_mode: VolumeMode::Dsp64Bit, muted: false, shuffle: false, repeat: RepeatMode::Off,
            orbit_radio: true, liked: Vec::new(), saved_mix_keys: Vec::new(),
            playlists: vec![
                Playlist { key: "afterdark".into(), name: "After Midnight".into(), songs: after_dark, smart: None },
                Playlist { key: "focus".into(), name: "Deep Focus".into(), songs: deep_focus, smart: None },
            ],
            play_history: Vec::new(), listen_later: Vec::new(), radio_stations: Vec::new(),
            theme: DeckThemeId::ObsidianLavender, color_mode: ColorMode::Dark,
            locale: LocaleId::En, slots: LayoutSlots::default(), dsp: DspConfig::default(),
            ai: AiEngineConfig::default(), au_chain: Default::default(), recent_searches: Vec::new(), ratings: Default::default(), play_counts: Default::default(), bookmarks: Vec::new(),
            library_folders: default_music_dir().into_iter().collect(),
            last_library_scan_unix: 0,
            extra_separators: Vec::new(),
            reference_recordings: Default::default(),
            liked_works: Vec::new(),
            removed_tracks: Vec::new(),
            hidden_mix_keys: Vec::new(),
            mix_nonces: Default::default(),
            visualizer_secs: 20,
            visualizer_enabled: false,
            visualizer_favorites: Vec::new(),
            visualizer_favorites_only: false,
            visualizer_locked: None,
        }
    }
}

/// A theme name from a newer build falls back to the default instead of failing the whole session
/// (playlists, likes, history all live in the same blob).
fn lenient_theme<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DeckThemeId, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

impl OrbisStore {
    pub fn load_session(&self, track_ids: &[String]) -> PersistedSession {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT val FROM kv_state WHERE key = 'session_v1'", [], |r| r.get(0))
            .ok();
        let Some(json) = raw else { return PersistedSession::default_for(track_ids); };
        let Ok(mut s) = serde_json::from_str::<PersistedSession>(&json) else {
            // Keep the unreadable blob so the next save_session cannot destroy it irrecoverably.
            let _ = self.conn.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1_bad', ?1)", params![json]);
            return PersistedSession::default_for(track_ids);
        };
        if let Some((queue, base_queue)) = self
            .conn
            .query_row("SELECT val FROM kv_state WHERE key = 'session_queue_v1'", [], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|q| serde_json::from_str::<(Vec<String>, Vec<String>)>(&q).ok())
        {
            (s.queue, s.base_queue) = (queue, base_queue);
        }
        let valid: HashSet<&str> = track_ids.iter().map(String::as_str).collect();
        s.queue.retain(|id| valid.contains(id.as_str()));
        s.base_queue.retain(|id| valid.contains(id.as_str()));
        // play_history keeps entries for offline volumes (unmounted NAS); readers skip unknown IDs.
        if s.queue.is_empty() {
            s.queue = track_ids.to_vec();
            s.base_queue = track_ids.to_vec();
        }
        if s.play_counts.is_empty() {
            for h in s.play_history.iter().filter(|h| h.played_pct >= COUNTED_PLAY_PCT) {
                *s.play_counts.entry(h.track_id.clone()).or_default() += 1;
            }
        }
        s.slot = s.slot.min(s.queue.len().saturating_sub(1));
        s.volume = s.volume.min(100);
        s.dsp = s.dsp.sanitized();
        if !s.elapsed.is_finite() || s.elapsed < 0.0 {
            s.elapsed = 0.0;
        }
        s
    }

    pub fn save_session(&self, session: &PersistedSession) -> Result<()> {
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(&session.queue, &session.base_queue), &mut h);
        let queue_hash = std::hash::Hasher::finish(&h);
        // One transaction: the blob (still the authority) and its table mirror never disagree after a crash.
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        if queue_hash != self.saved_queue_hash.get() {
            let queues = serde_json::to_string(&(&session.queue, &session.base_queue))?;
            tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_queue_v1', ?1)", params![queues])?;
        }
        let json = serde_json::to_string(session)?;
        tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1', ?1)", params![json])?;
        let mut synced = self.synced_user_state.borrow_mut();
        if synced.is_none() {
            *synced = Some(crate::user_state::load_synced(&tx)?);
        }
        let next = crate::user_state::sync_user_state(&tx, session, synced.as_ref().expect("loaded above"))?;
        tx.commit()?;
        self.saved_queue_hash.set(queue_hash);
        if next.is_some() {
            *synced = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_session_without_mix_fields_loads_empty() {
        let s: PersistedSession = serde_json::from_str("{}").unwrap();
        assert!(s.hidden_mix_keys.is_empty() && s.mix_nonces.is_empty());
    }

    #[test]
    fn play_counts_are_seeded_once_from_history() {
        let dir = std::env::temp_dir().join(format!("orbis-plays-{}", std::process::id()));
        let st = { std::fs::create_dir_all(&dir).unwrap(); OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap() };
        let entry = |pct: u8| PlayHistoryEntry { id: 0, track_id: "t".into(), played_at_unix: 1, played_pct: pct, duration: 1.0 };
        let mut s = PersistedSession { play_history: vec![entry(100), entry(31), entry(10)], ..Default::default() };
        st.save_session(&s).unwrap();
        assert_eq!(st.load_session(&[]).play_counts.get("t"), Some(&2), "only listens past the threshold count");
        s.play_counts.insert("t".into(), 40);
        st.save_session(&s).unwrap();
        assert_eq!(st.load_session(&[]).play_counts.get("t"), Some(&40), "existing counts are not re-seeded");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn queues_live_in_their_own_row() {
        let dir = std::env::temp_dir().join(format!("orbis-queue-row-{}", std::process::id()));
        let st = { std::fs::create_dir_all(&dir).unwrap(); OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap() };
        let ids: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        let s = PersistedSession { queue: vec!["c".into(), "a".into()], base_queue: vec!["a".into(), "c".into()], ..Default::default() };
        st.save_session(&s).unwrap();
        let blob: String = st.conn.query_row("SELECT val FROM kv_state WHERE key = 'session_v1'", [], |r| r.get(0)).unwrap();
        assert!(!blob.contains("\"queue\""), "the blob no longer carries the queue");
        let back = st.load_session(&ids);
        assert_eq!((back.queue, back.base_queue), (vec!["c".to_string(), "a".into()], vec!["a".to_string(), "c".into()]));
        // A blob saved by an older build still restores its queue.
        st.conn.execute("DELETE FROM kv_state WHERE key = 'session_queue_v1'", []).unwrap();
        st.conn.execute(r#"INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1', '{"queue":["b"],"base_queue":["b"]}')"#, []).unwrap();
        assert_eq!(st.load_session(&ids).queue, ["b"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
