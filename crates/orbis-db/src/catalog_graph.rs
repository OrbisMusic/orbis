use crate::OrbisStore;
use crate::Result;
use crate::bookmarks_and_profiles::exec_set_track_tag;
use orbis_types::UserTag;
use rusqlite::params;
use std::collections::{HashMap, HashSet};

const DEFAULT_TAG_SWATCHES: &[u32] = &[0x9c82f2, 0xe6a145, 0x38bdf8, 0x34d399, 0xf472b6, 0xf97316];

/// Cached SQLite classical metadata (`credits` composer roles and `works`/`movements` relations).
#[derive(Debug, Clone, Default)]
pub struct ClassicalGraphIndex {
    /// `track_id` -> deduplicated composer names from `credits` (`role = 'composer'`).
    pub composers_by_track: HashMap<String, Vec<String>>,
    /// `track_id` -> `(work_id, work_title, work_composer)` from `works` + `movements`.
    pub work_by_track: HashMap<String, (String, String, String)>,
    /// `track_id` -> who performs it: conductor, then orchestra, soloist, performer credits.
    pub performers_by_track: HashMap<String, Vec<String>>,
    /// `track_id` -> release/recording year, for tracks that belong to a work.
    pub year_by_track: HashMap<String, u16>,
    /// `track_id` -> its movement number within the work, for playing movements in order.
    pub movement_idx_by_track: HashMap<String, u32>,
    /// `work_id` -> catalogue number from the tags ("BWV 1007", "K. 550", "Op. 125"), when tagged.
    pub catalog_by_work: HashMap<String, String>,
}

fn default_swatch_for(name: &str) -> u32 {
    let hash = name.bytes().fold(0_usize, |acc, b| acc.wrapping_mul(31).wrapping_add(usize::from(b.to_ascii_lowercase())));
    DEFAULT_TAG_SWATCHES[hash % DEFAULT_TAG_SWATCHES.len()]
}

impl OrbisStore {
    /// Loads the unified user-tag list combining `user_tag_defs` and `track_tags` (single source of truth).
    pub fn load_user_tags(&self) -> Vec<UserTag> {
        let mut by_key: HashMap<String, UserTag> = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT name, color_hex FROM user_tag_defs ORDER BY LOWER(name) ASC")
            && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        {
            for (name, hex) in rows.flatten() {
                let id = name.trim().to_lowercase();
                if id.is_empty() {
                    continue;
                }
                let color_hex = u32::try_from(hex).unwrap_or_else(|_| default_swatch_for(&name));
                by_key.insert(id.clone(), UserTag { id, name: name.trim().to_string(), color_hex, track_ids: Vec::new() });
            }
        }
        let mut seen_pairs: HashSet<(String, String)> = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT tag, track_id FROM track_tags ORDER BY rowid ASC")
            && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            for (tag, tid) in rows.flatten() {
                let clean = tag.trim();
                let id = clean.to_lowercase();
                if id.is_empty() || tid.trim().is_empty() {
                    continue;
                }
                let entry = by_key.entry(id.clone()).or_insert_with(|| UserTag {
                    id,
                    name: clean.to_string(),
                    color_hex: default_swatch_for(clean),
                    track_ids: Vec::new(),
                });
                if seen_pairs.insert((entry.id.clone(), tid.clone())) {
                    entry.track_ids.push(tid);
                }
            }
        }
        let mut out: Vec<UserTag> = by_key.into_values().collect();
        out.sort_by_key(|t| t.id.clone());
        out
    }

    /// Creates a new tag definition if no tag with the same case-insensitive name exists yet.
    pub fn create_user_tag(&self, name: &str, color_hex: u32) -> Result<bool> {
        let clean: String = name.trim().chars().take(48).collect();
        if clean.is_empty() {
            return Ok(false);
        }
        let exists: i64 = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM user_tag_defs WHERE LOWER(name) = LOWER(?1)) \
             OR EXISTS(SELECT 1 FROM track_tags WHERE LOWER(tag) = LOWER(?1))",
            params![clean],
            |r| r.get(0),
        )?;
        if exists != 0 {
            return Ok(false);
        }
        self.conn.execute("INSERT OR IGNORE INTO user_tag_defs (name, color_hex) VALUES (?1, ?2)", params![clean, i64::from(color_hex)])?;
        Ok(true)
    }

    /// Deletes a user tag from both `user_tag_defs` and `track_tags` atomically.
    pub fn delete_user_tag(&self, name_or_id: &str) -> Result<bool> {
        let clean = name_or_id.trim();
        if clean.is_empty() {
            return Ok(false);
        }
        let tx = self.conn.unchecked_transaction()?;
        let d1 = tx.execute("DELETE FROM user_tag_defs WHERE LOWER(name) = LOWER(?1)", params![clean])?;
        let d2 = tx.execute("DELETE FROM track_tags WHERE LOWER(tag) = LOWER(?1)", params![clean])?;
        tx.commit()?;
        Ok(d1 + d2 > 0)
    }

    /// Direct fallback write for `track_tags` (used when operating without local core dispatch).
    pub fn set_track_tag(&self, track_id: &str, tag: &str, attached: bool) -> Result<()> {
        exec_set_track_tag(&self.conn, track_id, tag, attached)
    }

    /// Loads real composer credits and classical works/movements from SQLite for fast UI grouping.
    pub fn load_classical_graph(&self) -> ClassicalGraphIndex {
        let mut idx = ClassicalGraphIndex::default();
        if let Ok(mut stmt) = self.conn.prepare("SELECT track_id, person FROM credits WHERE LOWER(role) = 'composer' ORDER BY person ASC")
            && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            let mut seen: HashMap<String, HashSet<String>> = HashMap::new();
            for (tid, person) in rows.flatten() {
                let p = person.trim();
                if tid.is_empty() || p.is_empty() {
                    continue;
                }
                if seen.entry(tid.clone()).or_default().insert(p.to_lowercase()) {
                    idx.composers_by_track.entry(tid).or_default().push(p.to_string());
                }
            }
        }
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT track_id, person FROM credits WHERE LOWER(role) IN ('conductor', 'orchestra', 'soloist', 'performer') \
             ORDER BY CASE LOWER(role) WHEN 'conductor' THEN 0 WHEN 'orchestra' THEN 1 WHEN 'soloist' THEN 2 ELSE 3 END, rowid",
        ) && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            for (tid, person) in rows.flatten() {
                let p = person.trim();
                if tid.is_empty() || p.is_empty() {
                    continue;
                }
                let list = idx.performers_by_track.entry(tid).or_default();
                if !list.iter().any(|x| x.eq_ignore_ascii_case(p)) {
                    list.push(p.to_string());
                }
            }
        }
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT m.track_id, w.id, w.title, w.composer, m.idx, COALESCE(w.catalog_no, '') \
             FROM movements m JOIN works w ON w.id = m.work_id ORDER BY m.idx ASC",
        ) && let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?))
        }) {
            for (tid, wid, title, composer, mv, catalog) in rows.flatten() {
                if !tid.is_empty() && !title.trim().is_empty() {
                    if let Ok(mv) = u32::try_from(mv) {
                        idx.movement_idx_by_track.entry(tid.clone()).or_insert(mv);
                    }
                    if !catalog.trim().is_empty() {
                        idx.catalog_by_work.entry(wid.clone()).or_insert_with(|| catalog.trim().to_string());
                    }
                    idx.work_by_track.entry(tid).or_insert((wid, title.trim().to_string(), composer.trim().to_string()));
                }
            }
        }
        if let Ok(mut stmt) = self.conn.prepare("SELECT DISTINCT t.id, t.year FROM tracks t JOIN movements m ON m.track_id = t.id WHERE t.year > 0")
            && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        {
            for (tid, year) in rows.flatten() {
                if let Ok(y) = u16::try_from(year) {
                    idx.year_by_track.insert(tid, y);
                }
            }
        }
        idx
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::bookmarks_and_profiles::query_user_tags;

    fn temp_store(label: &str) -> OrbisStore {
        let dir = std::env::temp_dir().join(format!("orbis-cg-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        OrbisStore::open(&dir.join("test.sqlite"), dir).unwrap()
    }

    #[test]
    fn user_tags_stay_unified_between_defs_and_track_tags() {
        let st = temp_store("utags");
        assert!(st.create_user_tag("Audiophile", 0x38bdf8).unwrap());
        assert!(!st.create_user_tag("audiophile", 0x9c82f2).unwrap());
        st.set_track_tag("tr-1", "Late Night", true).unwrap();
        st.set_track_tag("tr-2", "Audiophile", true).unwrap();

        let all = st.load_user_tags();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "Audiophile");
        assert_eq!(all[0].color_hex, 0x38bdf8);
        assert_eq!(all[0].track_ids, vec!["tr-2"]);
        assert_eq!(all[1].name, "Late Night");
        assert_eq!(all[1].track_ids, vec!["tr-1"]);

        // Empty newly-created tag also surfaces in query_user_tags (Track Options / Facet Lens)
        assert!(st.create_user_tag("Vinyl", 0xe6a145).unwrap());
        let buckets = query_user_tags(&st.conn).unwrap();
        assert!(buckets.iter().any(|b| b.label == "Vinyl" && b.count == 0));

        assert!(st.delete_user_tag("audiophile").unwrap());
        assert_eq!(st.load_user_tags().len(), 2);
        assert!(!st.load_user_tags().iter().any(|t| t.id == "audiophile"));
    }

    #[test]
    fn loads_real_composer_credits_and_works() {
        let st = temp_store("classical");
        st.conn.execute("INSERT INTO credits (track_id, person, role) VALUES ('t1', 'Ludwig van Beethoven', 'composer')", []).unwrap();
        st.conn.execute("INSERT INTO credits (track_id, person, role) VALUES ('t1', 'Herbert von Karajan', 'conductor')", []).unwrap();
        st.conn.execute("INSERT INTO works (id, title, composer, catalog_no) VALUES ('w1', 'Symphony No. 9', 'Ludwig van Beethoven', 'Op. 125')", []).unwrap();
        st.conn.execute("INSERT INTO movements (work_id, idx, title, track_id) VALUES ('w1', 1, 'Allegro', 't1')", []).unwrap();

        st.conn
            .execute(
                "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, cluster_key, edition_label, audio_path, year) \
             VALUES ('t1', 'Allegro', 'Alb', 'BPO', 'Classical', 60, 44100, 16, 'FLAC', 'k', '', '/a.flac', 1963)",
                [],
            )
            .unwrap();

        let g = st.load_classical_graph();
        assert_eq!(g.year_by_track.get("t1"), Some(&1963));
        assert_eq!(g.movement_idx_by_track.get("t1"), Some(&1));
        assert_eq!(g.catalog_by_work.get("w1").map(String::as_str), Some("Op. 125"));
        assert_eq!(g.composers_by_track.get("t1").unwrap(), &vec!["Ludwig van Beethoven".to_string()]);
        assert_eq!(g.work_by_track.get("t1").unwrap().1, "Symphony No. 9");
        assert_eq!(g.performers_by_track.get("t1").unwrap(), &vec!["Herbert von Karajan".to_string()]);
    }
}
