use orbis_types::{AlbumEdition, Track};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

pub fn edition_label_for(track: &Track) -> String {
    if track.is_dsd {
        format!("DSD{:.0}", f64::from(track.sample_rate) / 44_100.0)
    } else if track.sample_rate >= 88_200 || track.bit_depth >= 24 {
        format!("Hi-Res {} {}-bit/{:.1}kHz", track.format, track.bit_depth, f64::from(track.sample_rate) / 1000.0)
    } else if track.is_lossy {
        format!("Lossy {}", track.format)
    } else {
        format!("CD {} {}-bit/{:.1}kHz", track.format, track.bit_depth, f64::from(track.sample_rate) / 1000.0)
    }
}

pub fn list_album_editions(conn: &Connection) -> anyhow::Result<Vec<AlbumEdition>> {
    let mut preferred_map = BTreeMap::<String, String>::new();
    {
        let mut st = conn.prepare("SELECT cluster_key, preferred_edition FROM album_clusters")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows.flatten() {
            preferred_map.insert(row.0, row.1);
        }
    }

    let mut groups: BTreeMap<(String, String), AlbumEdition> = BTreeMap::new();
    let mut lra_acc: BTreeMap<(String, String), (f32, u32)> = BTreeMap::new();
    let mut dr_acc: BTreeMap<(String, String), (f32, u32)> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT id, album, artist, cluster_key, edition_label, format, sample_rate, bit_depth, is_dsd, lra, dr_score \
         FROM tracks WHERE curation_state != 'hidden' ORDER BY cluster_key, sample_rate DESC, id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
            r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
            r.get::<_, u32>(6)?, r.get::<_, u8>(7)?, r.get::<_, i64>(8)? != 0,
            r.get::<_, Option<f32>>(9)?, r.get::<_, Option<f32>>(10)?,
        ))
    })?;
    for row in rows.flatten() {
        let (id, album, artist, ck, ed, fmt, sr, bd, is_dsd, lra, dr) = row;
        let key = (ck.clone(), ed.clone());
        let entry = groups.entry(key.clone()).or_insert_with(|| AlbumEdition {
            preferred: preferred_map.get(&ck).is_some_and(|p| p == &ed),
            cluster_key: ck, album_title: album, artist, edition_label: ed,
            format: fmt, sample_rate: sr, bit_depth: bd, is_dsd,
            track_ids: Vec::new(), avg_lra: None, avg_dr: None,
        });
        entry.track_ids.push(id);
        if let Some(val) = lra {
            let acc = lra_acc.entry(key.clone()).or_insert((0.0, 0));
            acc.0 += val; acc.1 += 1;
        }
        if let Some(val) = dr {
            let acc = dr_acc.entry(key).or_insert((0.0, 0));
            acc.0 += val; acc.1 += 1;
        }
    }
    let mut out: Vec<AlbumEdition> = groups
        .into_iter()
        .map(|(k, mut ed)| {
            if let Some((sum, cnt)) = lra_acc.get(&k) && *cnt > 0 { ed.avg_lra = Some(sum / *cnt as f32); }
            if let Some((sum, cnt)) = dr_acc.get(&k) && *cnt > 0 { ed.avg_dr = Some(sum / *cnt as f32); }
            ed
        })
        .collect();
    // Ensure each cluster has at least one preferred edition (highest sample rate fallback).
    let mut seen_pref = std::collections::HashSet::new();
    for ed in &out {
        if ed.preferred {
            seen_pref.insert(ed.cluster_key.clone());
        }
    }
    for ed in &mut out {
        if seen_pref.insert(ed.cluster_key.clone()) {
            ed.preferred = true;
        }
    }
    Ok(out)
}

pub fn set_preferred_edition(conn: &Connection, cluster_key: &str, edition_label: &str) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO album_clusters (cluster_key, title, artist, preferred_edition) \
         VALUES (?1, '', '', ?2) \
         ON CONFLICT(cluster_key) DO UPDATE SET preferred_edition = excluded.preferred_edition",
        params![cluster_key, edition_label],
    )?;
    Ok(())
}
