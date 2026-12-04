use crate::Result;
use orbis_types::{Credit, DeviceAudioProfile, FacetBucket, LensBookmark, LensCriteria};
use rusqlite::{Connection, params};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Unix seconds a track joined the library, for tracks scanned before `added_at` existed: the file's
/// creation time (when it was copied in), else its modified time. Offline files stay NULL until rescanned.
fn backfill_added_at(conn: &Connection) -> Result<()> {
    let rows: Vec<(String, String)> =
        conn.prepare("SELECT id, audio_path FROM tracks WHERE added_at IS NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
    let mut upd = conn.prepare("UPDATE tracks SET added_at = ?2 WHERE id = ?1")?;
    for (id, path) in rows {
        let Ok(meta) = std::fs::metadata(&path) else { continue };
        let Some(secs) = meta.created().or_else(|_| meta.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()) else { continue };
        upd.execute(params![id, secs.as_secs() as i64])?;
    }
    Ok(())
}

/// Applies v3 tables (`lens_bookmarks`, `track_tags`, `device_profiles`) and idempotently adds `tracks.dr_score`, `year`, `bpm`, `musical_key`.
pub fn ensure_v3_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(include_str!("../sql/0003_audiophile_and_bookmarks.sql"))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS track_tag_facts (track_id TEXT PRIMARY KEY, mb_release TEXT, mb_recording TEXT, mb_work TEXT, \
         isrc TEXT, barcode TEXT, label TEXT, catalog_number TEXT, total_tracks INTEGER, total_discs INTEGER)",
    )?;
    let mut stmt = conn.prepare("PRAGMA table_info(tracks)")?;
    let cols: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(1))?.flatten().collect();
    if !cols.iter().any(|c| c == "dr_score") {
        conn.execute("ALTER TABLE tracks ADD COLUMN dr_score REAL", [])?;
    }
    if !cols.iter().any(|c| c == "year") {
        conn.execute("ALTER TABLE tracks ADD COLUMN year INTEGER", [])?;
    }
    if !cols.iter().any(|c| c == "bpm") {
        conn.execute("ALTER TABLE tracks ADD COLUMN bpm REAL", [])?;
    }
    if !cols.iter().any(|c| c == "musical_key") {
        conn.execute("ALTER TABLE tracks ADD COLUMN musical_key TEXT", [])?;
    }
    if !cols.iter().any(|c| c == "added_at") {
        conn.execute("ALTER TABLE tracks ADD COLUMN added_at INTEGER", [])?;
        backfill_added_at(conn)?;
    }
    let mut stmt = conn.prepare("PRAGMA table_info(credits)")?;
    let has_from_tags = stmt.query_map([], |r| r.get::<_, String>(1))?.flatten().any(|col| col == "from_tags");
    if !has_from_tags {
        // Existing rows default to 0 (treated as hand-entered) so no credit is ever lost by the upgrade.
        conn.execute("ALTER TABLE credits ADD COLUMN from_tags INTEGER NOT NULL DEFAULT 0", [])?;
    }
    // v4: movements were keyed (work_id, idx), so two recordings of one work overwrote each other.
    let old_movements_pk: bool =
        conn.query_row("SELECT COUNT(*) FROM pragma_table_info('movements') WHERE name = 'idx' AND pk > 0", [], |r| r.get::<_, i64>(0))? > 0;
    if old_movements_pk {
        conn.execute_batch(
            "BEGIN IMMEDIATE; \
             CREATE TABLE movements_v4 (work_id TEXT NOT NULL, idx INTEGER NOT NULL, title TEXT NOT NULL, track_id TEXT NOT NULL, PRIMARY KEY (work_id, track_id)); \
             INSERT OR IGNORE INTO movements_v4 (work_id, idx, title, track_id) SELECT work_id, idx, title, track_id FROM movements; \
             DROP TABLE movements; \
             ALTER TABLE movements_v4 RENAME TO movements; \
             COMMIT;",
        )?;
    }
    // v5: Vorbis decoded as silence before the empty-packet fix; drop that analysis once so it reruns (a flag, so truly silent files aren't redone every launch).
    conn.execute_batch(
        "BEGIN IMMEDIATE; \
         UPDATE tracks SET lufs = NULL, mel_json = '[]' WHERE format = 'OGG' AND lufs <= -69.9 AND true_peak_dbtp <= -95.9 \
           AND NOT EXISTS (SELECT 1 FROM kv_state WHERE key = 'migr_vorbis_silence_v1'); \
         INSERT OR IGNORE INTO kv_state (key, val) VALUES ('migr_vorbis_silence_v1', '1'); \
         COMMIT;",
    )?;
    conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_movements_track ON movements(track_id);")?;
    // Covering index for `query_lens`: facet scans read these narrow columns in id order instead of wide track rows.
    // `_v3` appends `missing` so deleted-file rows stay excluded without table lookups.
    crate::tag_undo::ensure_tag_schema(conn)?;
    if conn.prepare("SELECT missing FROM tracks LIMIT 0").is_ok() {
        conn.execute_batch(
            "DROP INDEX IF EXISTS idx_tracks_lens; DROP INDEX IF EXISTS idx_tracks_lens_v2; CREATE INDEX IF NOT EXISTS idx_tracks_lens_v3 \
             ON tracks(id, genre, format, sample_rate, lra, dr_score, curation_state, is_online, musical_key, missing);",
        )?;
    }
    Ok(())
}

pub(crate) fn exec_save_device_profile(conn: &Connection, profile: &DeviceAudioProfile) -> Result<()> {
    let key = profile.device_uid.trim();
    if key.is_empty() {
        return Ok(());
    }
    let json = serde_json::to_string(profile)?;
    conn.execute("INSERT OR REPLACE INTO device_profiles (device_name, payload, updated_at) VALUES (?1, ?2, ?3)", params![key, json, now_unix()])?;
    Ok(())
}

pub(crate) fn query_device_profile(conn: &Connection, device_uid: &str) -> Result<Option<DeviceAudioProfile>> {
    let raw: Option<String> =
        conn.query_row("SELECT payload FROM device_profiles WHERE LOWER(device_name) = LOWER(?1)", params![device_uid.trim()], |r| r.get(0)).ok();
    Ok(raw.and_then(|j| serde_json::from_str::<DeviceAudioProfile>(&j).ok()).map(|mut p| {
        if let Some(d) = p.dsp.as_mut() {
            *d = d.sanitized();
        }
        p.resync_delay_ms = p.resync_delay_ms.min(2_000);
        p
    }))
}

pub(crate) fn exec_save_bookmark(conn: &Connection, name: &str, criteria: &LensCriteria) -> Result<LensBookmark> {
    let clean: String = name.trim().chars().take(80).collect();
    let final_name = if clean.is_empty() { "Saved Lens".to_string() } else { clean };
    let slug: String = final_name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).take(32).collect();
    let ts = now_unix().max(0) as u64;
    let id = format!("bm-{}-{ts}", if slug.is_empty() { "lens" } else { &slug });
    let json = serde_json::to_string(criteria)?;
    conn.execute(
        "INSERT OR REPLACE INTO lens_bookmarks (id, name, criteria_json, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, final_name, json, ts as i64],
    )?;
    Ok(LensBookmark { id, name: final_name, criteria: criteria.clone(), created_at: ts })
}

pub(crate) fn exec_delete_bookmark(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM lens_bookmarks WHERE id = ?1", params![id])?;
    Ok(())
}

pub(crate) fn query_bookmarks(conn: &Connection) -> Result<Vec<LensBookmark>> {
    let mut stmt = conn.prepare("SELECT id, name, criteria_json, created_at FROM lens_bookmarks ORDER BY created_at DESC LIMIT 64")?;
    let rows = stmt.query_map([], |r| {
        let json: String = r.get(2)?;
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, json, r.get::<_, i64>(3)?.max(0) as u64))
    })?;
    Ok(rows
        .flatten()
        .filter_map(|(id, name, json, created_at)| {
            serde_json::from_str::<LensCriteria>(&json).ok().map(|criteria| LensBookmark { id, name, criteria, created_at })
        })
        .collect())
}

pub(crate) fn exec_set_track_tag(conn: &Connection, track_id: &str, tag: &str, attached: bool) -> Result<()> {
    let clean: String = tag.trim().chars().take(48).collect();
    if track_id.trim().is_empty() || clean.is_empty() {
        return Ok(());
    }
    if attached {
        conn.execute(
            // Case-insensitive like the DELETE below, so "Jazz" then "jazz" is one tag, not two.
            "INSERT INTO track_tags (track_id, tag) SELECT ?1, ?2
             WHERE NOT EXISTS (SELECT 1 FROM track_tags WHERE track_id = ?1 AND LOWER(tag) = LOWER(?2))",
            params![track_id, clean],
        )?;
    } else {
        conn.execute("DELETE FROM track_tags WHERE track_id = ?1 AND LOWER(tag) = LOWER(?2)", params![track_id, clean])?;
    }
    Ok(())
}

pub(crate) fn query_track_tags(conn: &Connection, track_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT tag FROM track_tags WHERE track_id = ?1 ORDER BY tag ASC")?;
    let rows = stmt.query_map(params![track_id], |r| r.get::<_, String>(0))?;
    Ok(rows.flatten().collect())
}

pub(crate) fn query_user_tags(conn: &Connection) -> Result<Vec<FacetBucket>> {
    let mut stmt = conn.prepare(
        "SELECT name, cnt FROM ( \
            SELECT COALESCE(d.name, MIN(t.tag)) AS name, COUNT(t.track_id) AS cnt \
            FROM user_tag_defs d \
            LEFT JOIN track_tags t ON LOWER(t.tag) = LOWER(d.name) \
            GROUP BY LOWER(d.name) \
            UNION ALL \
            SELECT MIN(t.tag) AS name, COUNT(t.track_id) AS cnt \
            FROM track_tags t \
            WHERE NOT EXISTS (SELECT 1 FROM user_tag_defs d WHERE LOWER(d.name) = LOWER(t.tag)) \
            GROUP BY LOWER(t.tag) \
         ) ORDER BY cnt DESC, LOWER(name) ASC LIMIT 128",
    )?;
    let rows = stmt.query_map([], |r| Ok(FacetBucket { label: r.get(0)?, count: r.get::<_, i64>(1)?.max(0) as u64 }))?;
    Ok(rows.flatten().collect())
}

pub(crate) fn exec_save_credits_batch(conn: &mut Connection, credits: &[Credit]) -> Result<u64> {
    if credits.is_empty() {
        return Ok(0);
    }
    let tx = conn.transaction()?;
    let mut last_seq = 0_u64;
    let mut indexed_people = std::collections::HashSet::<(String, &'static str)>::new();
    let mut composed = std::collections::HashSet::<&str>::new();
    for c in credits.iter().take(4_096) {
        let person = c.person.trim();
        if c.track_id.trim().is_empty() || person.is_empty() {
            continue;
        }
        tx.execute("INSERT INTO credits (track_id, person, role) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", params![c.track_id, person, c.role.as_str()])?;
        if c.role.as_str().eq_ignore_ascii_case("composer") {
            composed.insert(c.track_id.as_str());
        }
        if indexed_people.insert((person.to_ascii_lowercase(), c.role.as_str())) {
            tx.execute(
                "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('credit', ?1, ?2, ?3, ?4)",
                params![c.track_id, person, c.role.as_str(), format!("{person} {}", c.role.as_str())],
            )?;
            last_seq = tx.last_insert_rowid().max(0) as u64;
        }
    }
    // Once per track, after all its credits are in: the group rows list every composer credit.
    composed.into_iter().try_for_each(|id| crate::classical_index::refresh_track(&tx, id))?;
    tx.commit()?;
    Ok(last_seq)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::ensure_v3_schema;
    use rusqlite::Connection;

    #[test]
    fn silent_vorbis_analysis_is_reset_once() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../sql/0001_init.sql")).unwrap();
        conn.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql")).unwrap();
        ensure_v3_schema(&conn).unwrap();
        conn.execute_batch("DELETE FROM kv_state WHERE key = 'migr_vorbis_silence_v1';").unwrap();
        let insert = |id: &str, format: &str| {
            let sql = "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, cluster_key, edition_label, audio_path, lufs, true_peak_dbtp, mel_json) VALUES (?1, 't', 'a', 'r', 'g', 1.0, 44100, 16, ?2, 'k', 'e', '/x', -70.0, -96.0, '[1.0]')";
            conn.execute(sql, [id, format]).unwrap();
        };
        insert("ogg", "OGG");
        insert("flac", "FLAC");
        ensure_v3_schema(&conn).unwrap();
        let state = |id: &str| {
            conn.query_row("SELECT lufs, mel_json FROM tracks WHERE id = ?1", [id], |r| Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, String>(1)?))).unwrap()
        };
        assert_eq!(state("ogg"), (None, "[]".into()));
        assert_eq!(state("flac"), (Some(-70.0), "[1.0]".into()));
        // Runs once: a silent OGG analysed after the fix keeps its analysis on the next launch.
        conn.execute("UPDATE tracks SET lufs = -70.0, mel_json = '[1.0]' WHERE id = 'ogg'", []).unwrap();
        ensure_v3_schema(&conn).unwrap();
        assert_eq!(state("ogg"), (Some(-70.0), "[1.0]".into()));
    }
}
