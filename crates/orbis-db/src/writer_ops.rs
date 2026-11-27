use crate::editions::edition_label_for;
use crate::writer::IngestTrack;
use anyhow::Result;
use orbis_types::{Movement, TrackAnalysis, Work};
use rusqlite::{Connection, params};
use std::path::Path;

pub(crate) fn open_rw_connection(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA mmap_size = 67108864;",
    )?;
    conn.execute_batch(include_str!("../sql/0001_init.sql"))?;
    conn.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql"))?;
    Ok(conn)
}

pub(crate) fn exec_ingest_batch(conn: &mut Connection, items: &[IngestTrack]) -> Result<u64> {
    let tx = conn.transaction()?;
    let mut last_seq = 0_u64;
    for item in items {
        let t = &item.track;
        let ck = t.cluster_key();
        let ed = edition_label_for(t);
        let wave_json = serde_json::to_string(&t.wave)?;
        tx.execute(
            "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('track', ?1, ?2, ?3, ?4)",
            params![
                t.id,
                t.title,
                format!("{} · {}", t.artist, t.album),
                format!("{} {} {} {} {}", t.title, t.artist, t.album, t.genre, item.label)
            ],
        )?;
        let seq = tx.last_insert_rowid().max(0) as u64;
        last_seq = seq;
        tx.execute(
            "INSERT OR REPLACE INTO tracks (id, title, album, artist, genre, label, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cluster_key, edition_label, curation_state, is_online, fingerprint_blake3, audio_path, cover_path, waveform_json, search_seq) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,1,?16,?17,?18,?19,?20)",
            params![
                t.id, t.title, t.album, t.artist, t.genre, item.label, t.duration, t.sample_rate, t.bit_depth,
                t.format.to_uppercase(), i64::from(t.is_lossy), i64::from(t.is_dsd), ck, ed, item.curation.as_str(),
                item.fingerprint_blake3, t.audio_path.to_string_lossy(),
                t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned()), wave_json, seq as i64
            ],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO album_clusters (cluster_key, title, artist, preferred_edition) VALUES (?1, ?2, ?3, ?4)",
            params![ck, t.album, t.artist, ed],
        )?;
        for c in &item.credits {
            tx.execute(
                "INSERT OR REPLACE INTO credits (track_id, person, role) VALUES (?1, ?2, ?3)",
                params![c.track_id, c.person, c.role.as_str()],
            )?;
            tx.execute(
                "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('credit', ?1, ?2, ?3, ?4)",
                params![c.track_id, c.person, c.role.as_str(), format!("{} {} {}", c.person, c.role.as_str(), t.title)],
            )?;
            last_seq = tx.last_insert_rowid().max(0) as u64;
        }
    }
    tx.commit()?;
    Ok(last_seq)
}

pub(crate) fn exec_save_analysis(conn: &Connection, an: &TrackAnalysis) -> Result<()> {
    let wave = serde_json::to_string(&an.waveform_256)?;
    let mel = serde_json::to_string(&an.mel_64)?;
    conn.execute(
        "UPDATE tracks SET lufs = ?1, true_peak_dbtp = ?2, lra = ?3, waveform_json = ?4, mel_json = ?5 WHERE id = ?6",
        params![an.integrated_lufs, an.true_peak_dbtp, an.loudness_range_lu, wave, mel, an.track_id],
    )?;
    Ok(())
}

pub(crate) fn exec_save_work(conn: &mut Connection, w: &Work, movements: &[Movement]) -> Result<u64> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO works (id, title, composer, catalog_no) VALUES (?1, ?2, ?3, ?4)",
        params![w.id, w.title, w.composer, w.catalog_no],
    )?;
    for mv in movements {
        tx.execute(
            "INSERT OR REPLACE INTO movements (work_id, idx, title, track_id) VALUES (?1, ?2, ?3, ?4)",
            params![mv.work_id, mv.index, mv.title, mv.track_id],
        )?;
    }
    let body = format!("{} {} {}", w.title, w.composer, w.catalog_no.as_deref().unwrap_or(""));
    tx.execute(
        "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('work', ?1, ?2, ?3, ?4)",
        params![w.id, w.title, w.composer, body],
    )?;
    let seq = tx.last_insert_rowid().max(0) as u64;
    tx.commit()?;
    Ok(seq)
}
