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
    pub queue: Vec<String>,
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
                Playlist { key: "afterdark".into(), name: "After Midnight".into(), songs: after_dark },
                Playlist { key: "focus".into(), name: "Deep Focus".into(), songs: deep_focus },
            ],
            play_history: Vec::new(), listen_later: Vec::new(), radio_stations: Vec::new(),
            theme: DeckThemeId::ObsidianLavender, color_mode: ColorMode::Dark,
            locale: LocaleId::En, slots: LayoutSlots::default(), dsp: DspConfig::default(),
            ai: AiEngineConfig::default(), au_chain: Default::default(), recent_searches: Vec::new(), ratings: Default::default(), bookmarks: Vec::new(),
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
        let valid: HashSet<&str> = track_ids.iter().map(String::as_str).collect();
        s.queue.retain(|id| valid.contains(id.as_str()));
        s.base_queue.retain(|id| valid.contains(id.as_str()));
        // play_history keeps entries for offline volumes (unmounted NAS); readers skip unknown IDs.
        if s.queue.is_empty() {
            s.queue = track_ids.to_vec();
            s.base_queue = track_ids.to_vec();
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
        let json = serde_json::to_string(session)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO kv_state (key, val) VALUES ('session_v1', ?1)",
            params![json],
        )?;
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
}
