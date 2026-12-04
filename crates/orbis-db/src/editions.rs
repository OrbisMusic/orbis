use orbis_types::{AlbumEdition, Track, TrackStat};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

/// Edition identity: the release tag from the album title ("Kind of Blue (2009 Remaster)" -> "2009 Remaster")
/// plus the file format, so two remasters in the same format stay separate versions.
pub fn edition_label_for(track: &Track) -> String {
    let fmt = format_label(track);
    match release_tag(&track.album) {
        Some(tag) => format!("{tag} · {fmt}"),
        None => fmt,
    }
}

/// Text inside the album title's first (...) or [...], e.g. "Deluxe Edition".
fn release_tag(album: &str) -> Option<String> {
    let start = album.find(['(', '['])?;
    let rest = &album[start + 1..];
    let tag = rest.split([')', ']']).next()?.trim();
    (!tag.is_empty()).then(|| tag.to_string())
}

fn format_label(track: &Track) -> String {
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

/// The edition rows of one album (`?1`, a seek on `idx_tracks_cluster`) or, when `one` is false, of every album.
pub(crate) fn edition_rows_sql(one: bool) -> String {
    format!(
        "SELECT id, album, artist, cluster_key, edition_label, format, sample_rate, bit_depth, is_dsd, lra, dr_score, lufs, true_peak_dbtp \
         FROM tracks WHERE curation_state != 'hidden' AND missing = 0{} ORDER BY cluster_key, sample_rate DESC, id",
        if one { " AND cluster_key = ?1" } else { "" }
    )
}

/// The editions of the album `cluster_key`, or of every album when `None`.
pub fn list_album_editions(conn: &Connection, cluster_key: Option<&str>) -> crate::Result<Vec<AlbumEdition>> {
    let mut preferred_map = BTreeMap::<String, String>::new();
    {
        let only = if cluster_key.is_some() { " WHERE cluster_key = ?1" } else { "" };
        let mut st = conn.prepare(&format!("SELECT cluster_key, preferred_edition FROM album_clusters{only}"))?;
        let rows = st.query_map(rusqlite::params_from_iter(cluster_key), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows.flatten() {
            preferred_map.insert(row.0, row.1);
        }
    }

    let mut groups: BTreeMap<(String, String), AlbumEdition> = BTreeMap::new();
    let mut lra_acc: BTreeMap<(String, String), (f32, u32)> = BTreeMap::new();
    let mut dr_acc: BTreeMap<(String, String), (f32, u32)> = BTreeMap::new();
    let mut stmt = conn.prepare(&edition_rows_sql(cluster_key.is_some()))?;
    let rows = stmt.query_map(rusqlite::params_from_iter(cluster_key), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, u32>(6)?,
            r.get::<_, u8>(7)?,
            r.get::<_, i64>(8)? != 0,
            r.get::<_, Option<f32>>(9)?,
            r.get::<_, Option<f32>>(10)?,
            r.get::<_, Option<f32>>(11)?,
            r.get::<_, Option<f32>>(12)?,
        ))
    })?;
    for row in rows.flatten() {
        let (id, album, artist, ck, ed, fmt, sr, bd, is_dsd, lra, dr, lufs, peak) = row;
        let key = (ck.clone(), ed.clone());
        let entry = groups.entry(key.clone()).or_insert_with(|| AlbumEdition {
            preferred: preferred_map.get(&ck).is_some_and(|p| p == &ed),
            cluster_key: ck,
            album_title: album,
            artist,
            edition_label: ed,
            format: fmt,
            sample_rate: sr,
            bit_depth: bd,
            is_dsd,
            track_ids: Vec::new(),
            avg_lra: None,
            avg_dr: None,
            avg_lufs: None,
            track_stats: Vec::new(),
        });
        entry.track_ids.push(id);
        entry.track_stats.push(TrackStat { lufs, dr, true_peak_dbtp: peak });
        if let Some(val) = lra {
            let acc = lra_acc.entry(key.clone()).or_insert((0.0, 0));
            acc.0 += val;
            acc.1 += 1;
        }
        if let Some(val) = dr {
            let acc = dr_acc.entry(key).or_insert((0.0, 0));
            acc.0 += val;
            acc.1 += 1;
        }
    }
    let mut out: Vec<AlbumEdition> = groups
        .into_iter()
        .map(|(k, mut ed)| {
            if let Some((sum, cnt)) = lra_acc.get(&k)
                && *cnt > 0
            {
                ed.avg_lra = Some(sum / *cnt as f32);
            }
            if let Some((sum, cnt)) = dr_acc.get(&k)
                && *cnt > 0
            {
                ed.avg_dr = Some(sum / *cnt as f32);
            }
            let lufs: Vec<f32> = ed.track_stats.iter().filter_map(|s| s.lufs).collect();
            if !lufs.is_empty() {
                ed.avg_lufs = Some(lufs.iter().sum::<f32>() / lufs.len() as f32);
            }
            ed
        })
        .collect();
    // Ensure each cluster has a preferred edition (fallback: highest DSD/sample-rate/bit-depth).
    let mut best_for_cluster = BTreeMap::<String, (usize, (bool, u32, u8))>::new();
    let mut has_pref = std::collections::HashSet::new();
    for (idx, ed) in out.iter().enumerate() {
        if ed.preferred {
            has_pref.insert(ed.cluster_key.clone());
        } else {
            let quality = (ed.is_dsd, ed.sample_rate, ed.bit_depth);
            let slot = best_for_cluster.entry(ed.cluster_key.clone()).or_insert((idx, quality));
            if quality > slot.1 {
                *slot = (idx, quality);
            }
        }
    }
    for (ck, (idx, _)) in best_for_cluster {
        if !has_pref.contains(&ck) {
            out[idx].preferred = true;
        }
    }
    Ok(out)
}

pub fn set_preferred_edition(conn: &Connection, cluster_key: &str, edition_label: &str) -> crate::Result<()> {
    conn.execute(
        "INSERT INTO album_clusters (cluster_key, title, artist, preferred_edition) \
         VALUES (?1, '', '', ?2) \
         ON CONFLICT(cluster_key) DO UPDATE SET preferred_edition = excluded.preferred_edition",
        params![cluster_key, edition_label],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::edition_label_for;
    use orbis_types::Track;

    fn tr(album: &str) -> Track {
        Track {
            id: "t".into(),
            title: "So What".into(),
            album: album.into(),
            artist: "Miles Davis".into(),
            genre: String::new(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: std::path::PathBuf::new(),
        }
    }

    #[test]
    fn remasters_in_the_same_format_get_different_labels() {
        let (a, b) = (edition_label_for(&tr("Kind of Blue (1997 CD)")), edition_label_for(&tr("Kind of Blue [2009 Remaster]")));
        assert_eq!(a, "1997 CD · CD FLAC 16-bit/44.1kHz");
        assert_eq!(b, "2009 Remaster · CD FLAC 16-bit/44.1kHz");
        assert_eq!(edition_label_for(&tr("Kind of Blue")), "CD FLAC 16-bit/44.1kHz");
        assert_eq!(edition_label_for(&tr("Kind of Blue ()")), "CD FLAC 16-bit/44.1kHz");
    }
}
