//! The demo seed: `seed/seed.json` in the app folder, a few tracks and mixes shown before the first scan.

use crate::OrbisStore;
use orbis_types::{Mix, Track};
use serde::Deserialize;
use std::path::PathBuf;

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

impl OrbisStore {
    /// The demo library of `seed/seed.json` in the app folder and its mixes; empty without one.
    pub fn load_seed(&self) -> (Vec<Track>, Vec<Mix>) {
        let mut tracks = Vec::new();
        let mut mixes = Vec::new();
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
                tracks.push(Track {
                    id: st.id,
                    title: st.title,
                    album: st.album,
                    artist: st.artist,
                    genre: st.genre,
                    duration: st.duration,
                    sample_rate: 44_100,
                    bit_depth: 16,
                    format: "FLAC".into(),
                    is_lossy: false,
                    is_dsd: false,
                    wave,
                    cover_path: Some(st.cover_path).filter(|p| p.exists()),
                    audio_path: st.audio_path,
                });
            }
            for (i, sm) in seed.mixes.into_iter().enumerate() {
                mixes.push(Mix {
                    key: format!("seed:{i}"),
                    art: (i % 10) as u8,
                    first: sm.first,
                    last: sm.last,
                    genre: sm.genre,
                    description: sm.description,
                    ids: sm.ids,
                    cover_path: Some(sm.cover_path).filter(|p| p.exists()),
                });
            }
        }
        (tracks, mixes)
    }
}
