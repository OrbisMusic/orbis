use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedSession {
    pub queue: Vec<String>,
    pub base_queue: Vec<String>,
    pub slot: usize,
    pub elapsed: f64,
    pub source: String,
    pub mix_index: Option<usize>,
    pub feature_index: usize,
    pub volume: u8,
    pub volume_mode: VolumeMode,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub orbit_radio: bool,
    pub liked: Vec<String>,
    pub saved_mixes: Vec<usize>,
    pub playlists: Vec<Playlist>,
    pub play_history: Vec<PlayHistoryEntry>,
    pub listen_later: Vec<ListenLaterItem>,
    pub theme: DeckThemeId,
    pub color_mode: ColorMode,
    pub locale: LocaleId,
    pub slots: LayoutSlots,
    pub dsp: DspConfig,
    pub ai: AiEngineConfig,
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
            queue: track_ids.to_vec(),
            base_queue: track_ids.to_vec(),
            slot: 0,
            elapsed: 0.0,
            source: "Your Shelf".into(),
            mix_index: None,
            feature_index: 0,
            volume: 72,
            volume_mode: VolumeMode::Dsp64Bit,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            orbit_radio: true,
            liked: Vec::new(),
            saved_mixes: Vec::new(),
            playlists: vec![
                Playlist {
                    key: "afterdark".into(),
                    name: "After Midnight".into(),
                    songs: after_dark,
                },
                Playlist {
                    key: "focus".into(),
                    name: "Deep Focus".into(),
                    songs: deep_focus,
                },
            ],
            play_history: Vec::new(),
            listen_later: Vec::new(),
            theme: DeckThemeId::ObsidianLavender,
            color_mode: ColorMode::Dark,
            locale: LocaleId::En,
            slots: LayoutSlots::default(),
            dsp: DspConfig::default(),
            ai: AiEngineConfig::default(),
        }
    }
}
