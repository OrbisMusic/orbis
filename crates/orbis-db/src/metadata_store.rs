use crate::OrbisStore;
use anyhow::Result;
use orbis_types::{AlbumMetadata, TrackMetadata};
use rusqlite::params;
use std::collections::HashMap;

const ALBUM_PREFIX: &str = "meta:album:";
const TRACK_PREFIX: &str = "meta:track:";

impl OrbisStore {
    pub fn save_album_metadata(&self, meta: &AlbumMetadata) -> Result<()> {
        let key = format!("{ALBUM_PREFIX}{}", meta.cluster_key);
        let json = serde_json::to_string(meta)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO kv_state (key, val) VALUES (?1, ?2)",
            params![key, json],
        )?;
        Ok(())
    }

    pub fn save_track_metadata(&self, meta: &TrackMetadata) -> Result<()> {
        let key = format!("{TRACK_PREFIX}{}", meta.track_id);
        let json = serde_json::to_string(meta)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO kv_state (key, val) VALUES (?1, ?2)",
            params![key, json],
        )?;
        Ok(())
    }

    pub fn load_all_album_metadata(&self) -> HashMap<String, AlbumMetadata> {
        let mut out = HashMap::new();
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT val FROM kv_state WHERE key LIKE 'meta:album:%'")
        else {
            return out;
        };
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for json in rows.flatten() {
                if let Ok(m) = serde_json::from_str::<AlbumMetadata>(&json) {
                    out.insert(m.cluster_key.clone(), m);
                }
            }
        }
        out
    }

    pub fn load_all_track_metadata(&self) -> HashMap<String, TrackMetadata> {
        let mut out = HashMap::new();
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT val FROM kv_state WHERE key LIKE 'meta:track:%'")
        else {
            return out;
        };
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for json in rows.flatten() {
                if let Ok(m) = serde_json::from_str::<TrackMetadata>(&json) {
                    out.insert(m.track_id.clone(), m);
                }
            }
        }
        out
    }
}
