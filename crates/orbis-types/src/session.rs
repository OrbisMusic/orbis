//! The UI session the store keeps (`kv_state` key `session_v1`); written through `StoreWrite::Session`.

use crate::{
    AiEngineConfig, ColorMode, DeckThemeId, DspConfig, LayoutSlots, ListenLaterItem, LocaleId, PlayHistoryEntry, Playlist, RadioStation, RepeatMode, VolumeMode,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PersistedSession {
    // The queue (and its slot) is the core's: `queue_store`.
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
    pub au_chain: crate::AuChainConfig,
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
    pub bookmarks: Vec<crate::Bookmark>,
    /// Folders scanned on import and watched for changes. Sessions saved before this field get ~/Music.
    pub library_folders: Vec<std::path::PathBuf>,
    /// Unix seconds when the last import scan started; files unchanged since then are not re-read.
    #[serde(default)]
    pub last_library_scan_unix: u64,
    /// Extra genre/credit separators beyond `;` (see [`SEPARATOR_CHOICES`]).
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
    /// Artist detail table: whether the user explicitly turned on the Artist column (hidden by default).
    #[serde(default)]
    pub artist_page_show_artist_col: bool,
    /// Album detail table: whether the user explicitly turned on the Album column (hidden by default).
    #[serde(default)]
    pub album_page_show_album_col: bool,
    /// Backup & cloud sync configuration (secrets are stored in macOS Keychain).
    #[serde(default)]
    pub backup: crate::BackupConfig,
    /// Automatically fetch metadata and lyrics from free online sources during library scans.
    #[serde(default = "default_true")]
    pub auto_enrich_on_scan: bool,
}

fn default_true() -> bool {
    true
}

/// A listen counts as a play once this much of the track was heard.
pub const COUNTED_PLAY_PCT: u8 = 30;

/// The separators a user may turn on. A fixed list keeps typos like an empty string out of the scanner.
pub const SEPARATOR_CHOICES: [&str; 4] = ["/", ",", "&", "+"];

/// The OS music folder (~/Music), the first entry of a fresh library.
pub fn default_music_dir() -> Option<std::path::PathBuf> {
    dirs::audio_dir().or_else(|| dirs::home_dir().map(|h| h.join("Music")))
}

impl Default for PersistedSession {
    fn default() -> Self {
        Self::default_for(&[])
    }
}

impl PersistedSession {
    pub fn default_for(track_ids: &[String]) -> Self {
        let pick = |idx: usize| track_ids.get(idx).cloned();
        let after_dark: Vec<String> = [0, 3, 5].into_iter().filter_map(pick).collect();
        let deep_focus: Vec<String> = [2, 4].into_iter().filter_map(pick).collect();
        Self {
            elapsed: 0.0,
            source: "Your Shelf".into(),
            mix_key: None,
            feature_index: 0,
            volume: 72,
            volume_mode: VolumeMode::Dsp64Bit,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            orbit_radio: true,
            liked: Vec::new(),
            saved_mix_keys: Vec::new(),
            playlists: vec![
                Playlist { key: "afterdark".into(), name: "After Midnight".into(), songs: after_dark, smart: None },
                Playlist { key: "focus".into(), name: "Deep Focus".into(), songs: deep_focus, smart: None },
            ],
            play_history: Vec::new(),
            listen_later: Vec::new(),
            radio_stations: Vec::new(),
            theme: DeckThemeId::ObsidianLavender,
            color_mode: ColorMode::Dark,
            locale: LocaleId::En,
            slots: LayoutSlots::default(),
            dsp: DspConfig::default(),
            ai: AiEngineConfig::default(),
            au_chain: Default::default(),
            recent_searches: Vec::new(),
            ratings: Default::default(),
            play_counts: Default::default(),
            bookmarks: Vec::new(),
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
            artist_page_show_artist_col: false,
            album_page_show_album_col: false,
            backup: Default::default(),
            auto_enrich_on_scan: true,
        }
    }
}

/// A theme name from a newer build falls back to the default instead of failing the whole session
/// (playlists, likes, history all live in the same blob).
fn lenient_theme<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<DeckThemeId, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::PersistedSession;

    #[test]
    fn old_session_without_auto_enrich_defaults_to_enabled() {
        let mut val = serde_json::to_value(PersistedSession::default()).expect("serialize session");
        val.as_object_mut().expect("object").remove("auto_enrich_on_scan");
        let parsed: PersistedSession = serde_json::from_value(val).expect("deserialize legacy session");
        assert!(parsed.auto_enrich_on_scan);
    }
}
