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
            "SELECT track_id, mb_release, mb_recording, mb_work, isrc, barcode, label, catalog_number, total_tracks, total_discs, \
             track_number, disc_number, album_artist FROM track_tag_facts WHERE track_id IN (SELECT value FROM json_each(?1))",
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
                    track_number: r.get(10)?,
                    disc_number: r.get(11)?,
                    album_artist: r.get(12)?,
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
        let end = format!("{prefix}\u{10FFFF}");
        let Ok(mut stmt) = self.conn.prepare("SELECT val FROM kv_state WHERE key >= ?1 AND key < ?2") else {
            return out;
        };
        if let Ok(rows) = stmt.query_map(params![prefix, end], |r| r.get::<_, String>(0)) {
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

    /// The profiles of these tracks, with the analyzer's measurements laid over them ([`Self::apply_measured`]);
    /// tracks without one are absent. Read by id: a library may hold a profile for every one of a million tracks.
    pub fn load_track_metadata(&self, ids: &[String]) -> HashMap<String, TrackMetadata> {
        let mut out = HashMap::new();
        let Ok(ids) = serde_json::to_string(ids) else { return out };
        let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT k.val, t.bpm, t.musical_key FROM json_each(?1) j JOIN kv_state k ON k.key = ?2 || j.value \
             LEFT JOIN tracks t ON t.id = j.value",
        ) else {
            return out;
        };
        let rows = stmt.query_map(params![ids, TRACK_PREFIX], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<f32>>(1)?, r.get::<_, Option<String>>(2)?)));
        if let Ok(rows) = rows {
            for (json, bpm, key) in rows.flatten() {
                if let Ok(mut m) = serde_json::from_str::<TrackMetadata>(&json) {
                    if bpm.is_some() || key.is_some() {
                        m.apply_measured(bpm, key);
                    }
                    out.insert(m.track_id.clone(), m);
                }
            }
        }
        out
    }

    /// BPM/key the analyzer measured from the audio of `id`; `None` when it measured neither.
    pub fn measured_tempo_key(&self, id: &str) -> Option<(Option<f32>, Option<String>)> {
        let mut stmt = self.conn.prepare_cached("SELECT bpm, musical_key FROM tracks WHERE id = ?1 AND (bpm IS NOT NULL OR musical_key IS NOT NULL)").ok()?;
        stmt.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }

    /// Lays what the analyzer measured for `m`'s track over it ([`TrackMetadata::apply_measured`]).
    pub fn apply_measured(&self, m: &mut TrackMetadata) {
        if let Some((bpm, key)) = self.measured_tempo_key(&m.track_id) {
            m.apply_measured(bpm, key);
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
