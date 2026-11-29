use anyhow::Result;
use orbis_types::{AlbumGraphDetails, Credit, CreditRole, LoudnessNormMode, Movement, Work};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

const TARGET_LUFS: f64 = -18.0;
/// Highest true peak allowed after gain; -1 dBTP leaves room for DAC/codec inter-sample overs (EBU R128 s1).
const PEAK_CEILING_DBTP: f64 = -1.0;

/// Computes EBU R128 normalization gain (dB) for a track or its album cluster (`-18.0 LUFS` target).
pub(crate) fn query_track_loudness_db(conn: &Connection, track_id: &str, mode: LoudnessNormMode) -> Option<f64> {
    let sql = match mode {
        LoudnessNormMode::Off => return None,
        LoudnessNormMode::Track => "SELECT lufs, true_peak_dbtp, duration FROM tracks WHERE id = ?1 AND lufs IS NOT NULL",
        LoudnessNormMode::Album => {
            "SELECT lufs, true_peak_dbtp, duration FROM tracks WHERE lufs IS NOT NULL \
             AND cluster_key = (SELECT cluster_key FROM tracks WHERE id = ?1)"
        }
    };
    let mut stmt = conn.prepare(sql).ok()?;
    let rows: Vec<(f64, Option<f64>, Option<f64>)> =
        stmt.query_map(params![track_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?.flatten().collect();
    normalization_gain_db(&rows)
}

/// Gain for `(lufs, true_peak_dbtp, duration_secs)` rows: duration-weighted energy mean of the
/// loudness (not an arithmetic mean of dB values), capped so the loudest true peak stays at or
/// below [`PEAK_CEILING_DBTP`] — positive gain never clips.
fn normalization_gain_db(rows: &[(f64, Option<f64>, Option<f64>)]) -> Option<f64> {
    let (mut energy, mut weight, mut peak) = (0.0, 0.0, f64::NEG_INFINITY);
    for &(lufs, tp, dur) in rows.iter().filter(|r| r.0.is_finite()) {
        let w = dur.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(1.0);
        energy += w * 10.0_f64.powf(lufs / 10.0);
        weight += w;
        if let Some(tp) = tp.filter(|t| t.is_finite()) { peak = peak.max(tp); }
    }
    if weight <= 0.0 { return None; }
    let gain = TARGET_LUFS - 10.0 * (energy / weight).log10();
    Some(gain.min(PEAK_CEILING_DBTP - peak).clamp(-12.0, 6.0))
}

/// Fetches Classical Works, Movements, and Credits attached to any track in `track_ids` (capped at 500).
pub(crate) fn query_album_graph(conn: &Connection, track_ids: &[String]) -> Result<AlbumGraphDetails> {
    let track_ids = &track_ids[..track_ids.len().min(500)];
    if track_ids.is_empty() {
        return Ok(AlbumGraphDetails::default());
    }
    let placeholders = (1..=track_ids.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",");

    let cred_sql = format!(
        "SELECT track_id, person, role FROM credits WHERE track_id IN ({placeholders}) ORDER BY role ASC, person ASC"
    );
    let mut cstmt = conn.prepare(&cred_sql)?;
    let params_ref: Vec<&dyn rusqlite::ToSql> = track_ids.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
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
        grouped.entry(row.0.id.clone()).or_insert_with(|| (row.0, Vec::new())).1.push(row.1);
    }

    Ok(AlbumGraphDetails {
        works: grouped.into_values().collect(),
        credits,
    })
}

#[cfg(test)]
mod tests {
    use super::normalization_gain_db;

    #[test]
    fn quiet_track_boost_is_capped_by_true_peak() {
        // -24 LUFS wants +6 dB, but a -3 dBTP peak only allows +2 dB.
        let g = normalization_gain_db(&[(-24.0, Some(-3.0), Some(200.0))]).expect("gain");
        assert!((g - 2.0).abs() < 1e-9, "got {g}");
    }

    #[test]
    fn album_loudness_is_energy_mean_weighted_by_duration() {
        // Equal durations at -10 and -20 LUFS average to ~-12.6 LUFS (energy), not -15 (arithmetic).
        let g = normalization_gain_db(&[(-10.0, Some(-20.0), Some(60.0)), (-20.0, Some(-20.0), Some(60.0))]).expect("gain");
        let want = -18.0 - 10.0 * ((10f64.powf(-1.0) + 10f64.powf(-2.0)) / 2.0).log10();
        assert!((g - want).abs() < 1e-9, "got {g}, want {want}");
    }

    #[test]
    fn missing_rows_give_no_gain() {
        assert_eq!(normalization_gain_db(&[]), None);
    }
}
