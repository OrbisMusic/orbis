use crate::catalog::display::{self, Refreshed};
use crate::metadata_store::{TRACK_PREFIX, save_meta};
use crate::writer::WriteOp;
use crate::{OrbisDb, OrbisStore, Result};
use orbis_types::catalog_keys::Renames;
use orbis_types::{TagFieldId, TagUndoSummary, TrackMetadata};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_UNDO_TX: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagUndoTrackOp {
    pub track_id: String,
    pub audio_path: PathBuf,
    pub prev_fields: Vec<(TagFieldId, Option<String>)>,
    pub post_stamp: Option<(u64, i64)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TagUndoPayload {
    pub ops: Vec<TagUndoTrackOp>,
    pub renames: Renames,
}

pub(crate) enum TagDbOp {
    RecordUndo { tx_id: String, label: String, track_count: u64, payload: TagUndoPayload },
    MarkUserEdits(Vec<(String, Vec<TagFieldId>)>),
}

pub(crate) fn ensure_tag_schema(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(track_tag_facts)")?;
    let cols: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(1))?.flatten().collect();
    for (name, ty) in [("track_number", "INTEGER"), ("disc_number", "INTEGER"), ("album_artist", "TEXT")] {
        if !cols.iter().any(|c| c == name) {
            conn.execute(&format!("ALTER TABLE track_tag_facts ADD COLUMN {name} {ty}"), [])?;
        }
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tag_undo_tx (\
            id TEXT PRIMARY KEY, \
            created_at INTEGER NOT NULL, \
            label TEXT NOT NULL, \
            track_count INTEGER NOT NULL, \
            ops_json BLOB NOT NULL\
         ); \
         CREATE INDEX IF NOT EXISTS idx_tag_undo_created ON tag_undo_tx(created_at DESC);",
    )?;
    Ok(())
}

pub(crate) fn exec_tag_op(conn: &mut Connection, generation: &AtomicU64, op: TagDbOp, out: &mut Refreshed) -> Result<()> {
    match op {
        TagDbOp::RecordUndo { tx_id, label, track_count, payload } => exec_record_undo(conn, &tx_id, &label, track_count, &payload),
        TagDbOp::MarkUserEdits(edits) => {
            exec_mark_user_edits(conn, &edits, out)?;
            if conn.total_changes() > 0 {
                generation.fetch_add(1, Ordering::Release);
            }
            Ok(())
        }
    }
}

fn exec_record_undo(conn: &mut Connection, tx_id: &str, label: &str, track_count: u64, payload: &TagUndoPayload) -> Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let blob = serde_json::to_vec(payload)?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO tag_undo_tx (id, created_at, label, track_count, ops_json) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![tx_id, now, label, track_count as i64, blob],
    )?;
    tx.execute(
        "DELETE FROM tag_undo_tx WHERE id NOT IN (SELECT id FROM tag_undo_tx ORDER BY created_at DESC, rowid DESC LIMIT ?1)",
        params![MAX_UNDO_TX as i64],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn exec_pop_undo(conn: &mut Connection) -> Result<Option<(TagUndoSummary, TagUndoPayload)>> {
    let tx = conn.transaction()?;
    let row: Option<(String, i64, String, i64, Vec<u8>)> = tx
        .query_row("SELECT id, created_at, label, track_count, ops_json FROM tag_undo_tx ORDER BY created_at DESC, rowid DESC LIMIT 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .optional()?;
    let Some((id, created_at, label, track_count, blob)) = row else {
        return Ok(None);
    };
    tx.execute("DELETE FROM tag_undo_tx WHERE id = ?1", params![id])?;
    tx.commit()?;
    let payload: TagUndoPayload = serde_json::from_slice(&blob)?;
    Ok(Some((TagUndoSummary { tx_id: id, label, track_count: track_count.max(0) as u64, created_at }, payload)))
}

fn exec_mark_user_edits(conn: &mut Connection, edits: &[(String, Vec<TagFieldId>)], out: &mut Refreshed) -> Result<()> {
    if edits.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    let mut ids = Vec::with_capacity(edits.len());
    for (track_id, fields) in edits {
        let mut meta =
            display::meta::<TrackMetadata>(&tx, TRACK_PREFIX, track_id)?.unwrap_or_else(|| TrackMetadata { track_id: track_id.clone(), ..Default::default() });
        for f in fields {
            meta.field_sources.insert(f.key().to_string(), "user".into());
            match f {
                TagFieldId::Title => meta.canonical_title = None,
                TagFieldId::Album => meta.canonical_album = None,
                TagFieldId::TrackNumber => meta.track_number = None,
                TagFieldId::DiscNumber => meta.disc_number = None,
                _ => {}
            }
        }
        save_meta(&tx, TRACK_PREFIX, track_id, &meta)?;
        ids.push(track_id.clone());
    }
    display::refresh(&tx, &ids, out)?;
    tx.commit()?;
    Ok(())
}

impl OrbisStore {
    pub fn load_latest_tag_undo(&self) -> Option<TagUndoSummary> {
        self.conn
            .query_row("SELECT id, created_at, label, track_count FROM tag_undo_tx ORDER BY created_at DESC, rowid DESC LIMIT 1", [], |r| {
                Ok(TagUndoSummary { tx_id: r.get(0)?, created_at: r.get(1)?, label: r.get(2)?, track_count: r.get::<_, i64>(3)?.max(0) as u64 })
            })
            .ok()
    }
}

impl OrbisDb {
    pub fn record_tag_undo(&self, tx_id: &str, label: &str, track_count: u64, payload: &TagUndoPayload) -> Result<()> {
        let op = TagDbOp::RecordUndo { tx_id: tx_id.to_string(), label: label.to_string(), track_count, payload: payload.clone() };
        self.send_op(|tx| WriteOp::TagOp(op, tx))
    }

    pub fn mark_user_tag_edits(&self, edits: Vec<(String, Vec<TagFieldId>)>) -> Result<()> {
        self.send_op(|tx| WriteOp::TagOp(TagDbOp::MarkUserEdits(edits), tx))
    }

    pub fn pop_tag_undo(&self) -> Result<Option<(TagUndoSummary, TagUndoPayload)>> {
        self.send_op(WriteOp::PopTagUndo)
    }

    pub fn load_latest_tag_undo(&self) -> Option<TagUndoSummary> {
        self.with_reader(|c| {
            c.query_row("SELECT id, created_at, label, track_count FROM tag_undo_tx ORDER BY created_at DESC, rowid DESC LIMIT 1", [], |r| {
                Ok(TagUndoSummary { tx_id: r.get(0)?, created_at: r.get(1)?, label: r.get(2)?, track_count: r.get::<_, i64>(3)?.max(0) as u64 })
            })
            .map(Some)
            .or_else(|e| if matches!(e, rusqlite::Error::QueryReturnedNoRows) { Ok(None) } else { Err(e.into()) })
        })
        .ok()
        .flatten()
    }
}
