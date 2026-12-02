use crate::OrbisStore;
use anyhow::Result;
use orbis_types::{AlbumMetadata, ArtistMetadata, TrackMetadata};
use rusqlite::params;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;

const ALBUM_PREFIX: &str = "meta:album:";
const TRACK_PREFIX: &str = "meta:track:";
const ARTIST_PREFIX: &str = "meta:artist:";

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

    fn save_meta<T: Serialize>(&self, prefix: &str, id: &str, meta: &T) -> Result<()> {
        let json = serde_json::to_string(meta)?;
        self.conn.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES (?1, ?2)", params![format!("{prefix}{id}"), json])?;
        Ok(())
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

    pub fn save_album_metadata(&self, meta: &AlbumMetadata) -> Result<()> {
        self.save_meta(ALBUM_PREFIX, &meta.cluster_key, meta)
    }

    pub fn save_track_metadata(&self, meta: &TrackMetadata) -> Result<()> {
        self.save_meta(TRACK_PREFIX, &meta.track_id, meta)
    }

    pub fn save_artist_metadata(&self, meta: &ArtistMetadata) -> Result<()> {
        self.save_meta(ARTIST_PREFIX, &meta.artist_key, meta)
    }

    pub fn load_all_album_metadata(&self) -> HashMap<String, AlbumMetadata> {
        self.load_meta(ALBUM_PREFIX, |m: &AlbumMetadata| m.cluster_key.clone())
    }

    pub fn load_all_track_metadata(&self) -> HashMap<String, TrackMetadata> {
        self.load_meta(TRACK_PREFIX, |m: &TrackMetadata| m.track_id.clone())
    }

    /// BPM/key measured from the audio by the analyzer, keyed by track id (preferred over the AI guess).
    pub fn load_measured_tempo_key(&self) -> HashMap<String, (Option<f32>, Option<String>)> {
        let Ok(mut stmt) = self.conn.prepare("SELECT id, bpm, musical_key FROM tracks WHERE bpm IS NOT NULL OR musical_key IS NOT NULL") else {
            return HashMap::new();
        };
        stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?)))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    pub fn load_all_artist_metadata(&self) -> HashMap<String, ArtistMetadata> {
        self.load_meta(ARTIST_PREFIX, |m: &ArtistMetadata| m.artist_key.clone())
    }
}
