use crate::OrbisStore;
use crate::Result;
use orbis_types::{AlbumMetadata, ArtistMetadata, TrackMetadata};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;

pub(crate) const ALBUM_PREFIX: &str = "meta:album:";
pub(crate) const TRACK_PREFIX: &str = "meta:track:";
pub(crate) const ARTIST_PREFIX: &str = "meta:artist:";

impl OrbisStore {
    /// Tag facts for these tracks; tracks without a row (or a database without the table yet) are absent.
    pub fn load_tag_facts(&self, track_ids: &[String]) -> HashMap<String, orbis_types::TagFacts> {
        let mut out = HashMap::new();
        let Ok(ids) = serde_json::to_string(track_ids) else { return out };
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT track_id, mb_release, mb_recording, mb_work, isrc, barcode, label, catalog_number, total_tracks, total_discs \
             FROM track_tag_facts WHERE track_id IN (SELECT value FROM json_each(?1))",
        ) else {
            return out;
        };
        let rows = stmt.query_map(params![ids], |r| {
            Ok((
                r.get::<_, String>(0)?,
                orbis_types::TagFacts {
                    mb_release: r.get(1)?,
                    mb_recording: r.get(2)?,
                    mb_work: r.get(3)?,
                    isrc: r.get(4)?,
                    barcode: r.get(5)?,
                    label: r.get(6)?,
                    catalog_number: r.get(7)?,
                    total_tracks: r.get(8)?,
                    total_discs: r.get(9)?,
                },
            ))
        });
        if let Ok(rows) = rows {
            out.extend(rows.flatten());
        }
        out
    }

    /// Rows that no longer parse (older/newer schema) are skipped, not fatal.
    fn load_meta<T: DeserializeOwned>(&self, prefix: &str, id_of: impl Fn(&T) -> String) -> HashMap<String, T> {
        let mut out = HashMap::new();
        let Ok(mut stmt) = self.conn.prepare("SELECT val FROM kv_state WHERE key LIKE ?1") else {
            return out;
        };
        if let Ok(rows) = stmt.query_map(params![format!("{prefix}%")], |r| r.get::<_, String>(0)) {
            for json in rows.flatten() {
                if let Ok(m) = serde_json::from_str::<T>(&json) {
                    out.insert(id_of(&m), m);
                }
            }
        }
        out
    }

    pub fn load_all_album_metadata(&self) -> HashMap<String, AlbumMetadata> {
        self.load_meta(ALBUM_PREFIX, |m: &AlbumMetadata| m.cluster_key.clone())
    }

    /// Every track profile, with the analyzer's measurements laid over it ([`Self::apply_measured`]).
    pub fn load_all_track_metadata(&self) -> HashMap<String, TrackMetadata> {
        let mut all = self.load_meta(TRACK_PREFIX, |m: &TrackMetadata| m.track_id.clone());
        for m in all.values_mut() {
            self.apply_measured(m);
        }
        all
    }

    /// BPM/key the analyzer measured from the audio of `id`; `None` when it measured neither.
    pub fn measured_tempo_key(&self, id: &str) -> Option<(Option<f32>, Option<String>)> {
        let mut stmt = self.conn.prepare_cached("SELECT bpm, musical_key FROM tracks WHERE id = ?1 AND (bpm IS NOT NULL OR musical_key IS NOT NULL)").ok()?;
        stmt.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }

    /// The measured BPM wins over the AI guess; the measured key (less stable than BPM) only fills a missing one.
    pub fn apply_measured(&self, m: &mut TrackMetadata) {
        let Some((bpm, key)) = self.measured_tempo_key(&m.track_id) else { return };
        if bpm.is_some() {
            m.bpm = bpm;
            m.field_sources.insert("bpm".into(), "measured".into());
        }
        if m.musical_key.as_deref().is_none_or(|k| k.trim().is_empty()) && key.is_some() {
            m.musical_key = key;
            m.field_sources.insert("musical_key".into(), "measured".into());
        }
    }

    pub fn load_all_artist_metadata(&self) -> HashMap<String, ArtistMetadata> {
        self.load_meta(ARTIST_PREFIX, |m: &ArtistMetadata| m.artist_key.clone())
    }
}

/// One `kv_state` row per album, track or artist profile, keyed by its id.
pub(crate) fn save_meta<T: Serialize>(conn: &Connection, prefix: &str, id: &str, meta: &T) -> Result<()> {
    let json = serde_json::to_string(meta)?;
    conn.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES (?1, ?2)", params![format!("{prefix}{id}"), json])?;
    Ok(())
}
