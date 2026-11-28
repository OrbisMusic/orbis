use anyhow::Result;
use orbis_types::{AlbumGraphDetails, Credit, CreditRole, LoudnessNormMode, Movement, Work};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

const TARGET_LUFS: f64 = -18.0;

/// Computes EBU R128 normalization gain (dB) for a track or its album cluster (`-18.0 LUFS` target).
pub(crate) fn query_track_loudness_db(
    conn: &Connection,
    track_id: &str,
    mode: LoudnessNormMode,
) -> Option<f64> {
    let lufs: Option<f64> = match mode {
        LoudnessNormMode::Off => return None,
        LoudnessNormMode::Track => conn
            .query_row("SELECT lufs FROM tracks WHERE id = ?1", params![track_id], |r| r.get(0))
            .ok()
            .flatten(),
        LoudnessNormMode::Album => conn
            .query_row(
                "SELECT AVG(lufs) FROM tracks WHERE lufs IS NOT NULL AND cluster_key = (SELECT cluster_key FROM tracks WHERE id = ?1)",
                params![track_id],
                |r| r.get(0),
            )
            .ok()
            .flatten(),
    };
    let val = lufs.filter(|v| v.is_finite())?;
    Some((TARGET_LUFS - val).clamp(-12.0, 6.0))
}

/// Fetches Classical Works, Movements, and Credits attached to any track in `track_ids`.
pub(crate) fn query_album_graph(
    conn: &Connection,
    track_ids: &[String],
) -> Result<AlbumGraphDetails> {
    if track_ids.is_empty() {
        return Ok(AlbumGraphDetails::default());
    }
    let placeholders = (1..=track_ids.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(",");

    let cred_sql = format!(
        "SELECT track_id, person, role FROM credits WHERE track_id IN ({placeholders}) ORDER BY role ASC, person ASC"
    );
    let mut cstmt = conn.prepare(&cred_sql)?;
    let params_ref: Vec<&dyn rusqlite::ToSql> = track_ids
        .iter()
        .map(|s| s as &dyn rusqlite::ToSql)
        .collect();
    let credits: Vec<Credit> = cstmt
        .query_map(params_ref.as_slice(), |r| {
            Ok(Credit {
                track_id: r.get(0)?,
                person: r.get(1)?,
                role: CreditRole::parse(&r.get::<_, String>(2)?),
            })
        })?
        .flatten()
        .collect();

    let work_sql = format!(
        "SELECT w.id, w.title, w.composer, w.catalog_no, m.idx, m.title, m.track_id \
         FROM movements m JOIN works w ON w.id = m.work_id \
         WHERE m.track_id IN ({placeholders}) \
         ORDER BY w.title ASC, m.idx ASC"
    );
    let mut wstmt = conn.prepare(&work_sql)?;
    let mut grouped: BTreeMap<String, (Work, Vec<Movement>)> = BTreeMap::new();
    let rows = wstmt.query_map(params_ref.as_slice(), |r| {
        Ok((
            Work {
                id: r.get(0)?,
                title: r.get(1)?,
                composer: r.get(2)?,
                catalog_no: r.get(3)?,
            },
            Movement {
                work_id: r.get(0)?,
                index: r.get::<_, i64>(4)?.max(0) as u16,
                title: r.get(5)?,
                track_id: r.get(6)?,
            },
        ))
    })?;
    for row in rows.flatten() {
        grouped
            .entry(row.0.id.clone())
            .or_insert_with(|| (row.0, Vec::new()))
            .1
            .push(row.1);
    }

    Ok(AlbumGraphDetails {
        works: grouped.into_values().collect(),
        credits,
    })
}
