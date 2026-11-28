use super::*;

impl OrbisDb {
    pub fn query_lens(&self, criteria: &LensCriteria) -> Result<LensResult> {
        self.with_reader(|c| query_lens(c, criteria))
    }
    pub fn list_album_editions(&self) -> Result<Vec<AlbumEdition>> {
        self.with_reader(list_album_editions)
    }
    pub fn track_loudness_db(&self, track_id: &str, mode: LoudnessNormMode) -> Option<f64> {
        self.with_reader(|c| Ok(query_track_loudness_db(c, track_id, mode)))
            .ok()
            .flatten()
    }
    pub fn album_graph(&self, track_ids: &[String]) -> Result<AlbumGraphDetails> {
        self.with_reader(|c| query_album_graph(c, track_ids))
    }

    pub fn max_search_seq(&self) -> Result<u64> {
        self.with_reader(|conn| {
            let seq: i64 =
                conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM search_outbox", [], |r| {
                    r.get(0)
                })?;
            Ok(seq.max(0) as u64)
        })
    }

    pub fn fetch_outbox_since(&self, since_seq: u64) -> Result<Vec<SearchOutboxDoc>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT seq, entity_kind, entity_id, title, subtitle, body FROM search_outbox WHERE seq > ?1 ORDER BY seq ASC")?;
            let rows = stmt.query_map(params![since_seq as i64], |r| {
                Ok(SearchOutboxDoc {
                    seq: r.get::<_, i64>(0)?.max(0) as u64,
                    entity_kind: r.get(1)?,
                    entity_id: r.get(2)?,
                    title: r.get(3)?,
                    subtitle: r.get(4)?,
                    body: r.get(5)?,
                })
            })?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn list_tracks_with_embeddings(
        &self,
    ) -> Result<Vec<(String, CurationState, bool, Vec<f32>)>> {
        self.with_reader(|conn| {
            let mut stmt =
                conn.prepare("SELECT id, curation_state, is_online, mel_json FROM tracks")?;
            let rows = stmt.query_map([], |r| {
                let mel_str: String = r.get(3)?;
                Ok((
                    r.get(0)?,
                    CurationState::parse(&r.get::<_, String>(1)?),
                    r.get::<_, i64>(2)? != 0,
                    serde_json::from_str(&mel_str).unwrap_or_default(),
                ))
            })?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn list_remote_devices(&self) -> Result<Vec<(PairedDevice, String)>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT id, name, created_at, revoked, token_hash FROM remote_devices ORDER BY created_at DESC")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    PairedDevice {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        created_at: r.get::<_, i64>(2)?.max(0) as u64,
                        revoked: r.get::<_, i64>(3)? != 0,
                    },
                    r.get(4)?,
                ))
            })?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn list_gear_profiles(&self) -> Result<Vec<GearProfile>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT payload FROM gear_profiles ORDER BY name ASC")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows
                .flatten()
                .filter_map(|j| serde_json::from_str(&j).ok())
                .collect())
        })
    }
}
