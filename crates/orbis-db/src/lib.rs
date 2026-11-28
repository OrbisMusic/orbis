pub mod bookmarks_and_profiles;
pub mod catalog_graph;
pub mod editions;
mod graph_queries;
pub mod lens;
pub mod metadata_store;
pub mod scanner;
pub mod tag_credits;
pub mod writer;
mod writer_ops;

pub use catalog_graph::ClassicalGraphIndex;
pub use writer::{IngestTrack, OrbisDb, SearchOutboxDoc};

use anyhow::Result;
use orbis_types::{
    AiEngineConfig, ColorMode, DeckThemeId, DspConfig, LayoutSlots, ListenLaterItem, LocaleId, Mix,
    PlayHistoryEntry, Playlist, RadioStation, RepeatMode, Track, VolumeMode,
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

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
    pub radio_stations: Vec<RadioStation>,
    pub theme: DeckThemeId,
    pub color_mode: ColorMode,
    pub locale: LocaleId,
    pub slots: LayoutSlots,
    pub dsp: DspConfig,
    pub ai: AiEngineConfig,
    #[serde(default)]
    pub recent_searches: Vec<String>,
    /// "t:<track id>" / "al:<album key>" / "ar:<artist key>" -> 1..=5 stars.
    #[serde(default)]
    pub ratings: std::collections::BTreeMap<String, u8>,
}

impl Default for PersistedSession { fn default() -> Self { Self::default_for(&[]) } }

impl PersistedSession {
    pub fn default_for(track_ids: &[String]) -> Self {
        let pick = |idx: usize| track_ids.get(idx).cloned();
        let after_dark: Vec<String> = [0, 3, 5].into_iter().filter_map(pick).collect();
        let deep_focus: Vec<String> = [2, 4].into_iter().filter_map(pick).collect();
        Self {
            queue: track_ids.to_vec(), base_queue: track_ids.to_vec(), slot: 0, elapsed: 0.0,
            source: "Your Shelf".into(), mix_index: None, feature_index: 0, volume: 72,
            volume_mode: VolumeMode::Dsp64Bit, muted: false, shuffle: false, repeat: RepeatMode::Off,
            orbit_radio: true, liked: Vec::new(), saved_mixes: Vec::new(),
            playlists: vec![
                Playlist { key: "afterdark".into(), name: "After Midnight".into(), songs: after_dark },
                Playlist { key: "focus".into(), name: "Deep Focus".into(), songs: deep_focus },
            ],
            play_history: Vec::new(), listen_later: Vec::new(), radio_stations: Vec::new(),
            theme: DeckThemeId::ObsidianLavender, color_mode: ColorMode::Dark,
            locale: LocaleId::En, slots: LayoutSlots::default(), dsp: DspConfig::default(),
            ai: AiEngineConfig::default(), recent_searches: Vec::new(), ratings: Default::default(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct SeedFile {
    tracks: Vec<SeedTrack>,
    mixes: Vec<SeedMix>,
}

#[derive(Debug, Deserialize)]
struct SeedTrack {
    id: String,
    title: String,
    album: String,
    artist: String,
    genre: String,
    duration: f64,
    wave: Vec<u16>,
    cover_path: PathBuf,
    audio_path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct SeedMix {
    first: String,
    last: String,
    genre: String,
    description: String,
    ids: Vec<String>,
    cover_path: PathBuf,
}

pub struct OrbisStore {
    conn: Connection,
    app_dir: PathBuf,
}

/// 64-bit FNV-1a; stable across releases because track/work ids are derived from it.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn restrict_private_dir(path: &Path) { restrict_mode(path, 0o700); }
pub fn restrict_private_file(path: &Path) { restrict_mode(path, 0o600); }

fn restrict_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

impl OrbisStore {
    pub fn app_support_dir() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| std::env::temp_dir().join(format!("orbis-data-{}", std::process::id())))
            .join("app.orbis.music")
    }

    pub fn open_default() -> Result<Self> {
        let dir = Self::app_support_dir();
        std::fs::create_dir_all(&dir)?;
        restrict_private_dir(&dir);
        Self::open(&dir.join("orbis.sqlite"), dir)
    }

    pub fn open(db_path: &Path, app_dir: PathBuf) -> Result<Self> {
        let conn = writer_ops::open_rw_connection(db_path)?;
        restrict_private_file(db_path);
        Ok(Self { conn, app_dir })
    }

    pub fn load_catalog(&self) -> (Vec<Track>, Vec<Mix>) {
        let mut tracks = Vec::new();
        let mut mixes = Vec::new();
        let mut seen_ids = HashSet::new();
        let seed_path = self.app_dir.join("seed/seed.json");
        if let Ok(raw) = std::fs::read_to_string(&seed_path)
            && let Ok(seed) = serde_json::from_str::<SeedFile>(&raw)
        {
            for st in seed.tracks {
                let peak = st.wave.iter().copied().max().unwrap_or(1).max(1);
                let wave = if peak <= 255 {
                    st.wave.into_iter().map(|v| v as u8).collect()
                } else {
                    st.wave.into_iter().map(|v| ((u32::from(v) * 255) / u32::from(peak)) as u8).collect()
                };
                seen_ids.insert(st.id.clone());
                tracks.push(Track {
                    id: st.id, title: st.title, album: st.album, artist: st.artist, genre: st.genre,
                    duration: st.duration, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(),
                    is_lossy: false, is_dsd: false, wave,
                    cover_path: Some(st.cover_path).filter(|p| p.exists()),
                    audio_path: st.audio_path,
                });
            }
            for sm in seed.mixes {
                mixes.push(Mix {
                    first: sm.first, last: sm.last, genre: sm.genre, description: sm.description,
                    ids: sm.ids, cover_path: Some(sm.cover_path).filter(|p| p.exists()),
                });
            }
        }
        if let Ok(mut stmt) = self.conn.prepare("SELECT payload FROM user_tracks ORDER BY rowid DESC")
            && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0))
        {
            for payload in rows.flatten() {
                if let Ok(t) = serde_json::from_str::<Track>(&payload)
                    && t.audio_path.exists()
                    && seen_ids.insert(t.id.clone())
                {
                    tracks.push(t);
                }
            }
        }
        (tracks, mixes)
    }

    pub fn save_user_tracks(&self, tracks: &[Track]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut count = 0;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO user_tracks (id, payload) VALUES (?1, ?2)",
            )?;
            for t in tracks {
                let json = serde_json::to_string(t)?;
                stmt.execute(params![t.id, json])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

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
        s.play_history.retain(|h| valid.contains(h.track_id.as_str()));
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
