use super::*;

pub(super) fn parse_cue_tracks(cue_path: &Path) -> Vec<Track> {
    let Ok(raw) = fs::read_to_string(cue_path) else {
        return Vec::new();
    };
    let dir = cue_path.parent().unwrap_or_else(|| Path::new("."));
    let (mut album, mut artist, mut file_path) =
        ("Cue Album".to_string(), "Unknown Artist".to_string(), None);
    let mut entries: Vec<(u16, String, String, std::path::PathBuf, f64)> = Vec::new();
    let mut cur: Option<(u16, String, String, std::path::PathBuf, f64)> = None;
    for line in raw.lines().map(str::trim) {
        let up = line.to_ascii_uppercase();
        let val = || {
            line.find('"').and_then(|s| {
                line[s + 1..]
                    .find('"')
                    .map(|e| line[s + 1..s + 1 + e].to_string())
            })
        };
        if up.starts_with("FILE ") {
            if let Some(f) = val() {
                file_path = Some(dir.join(f));
            }
        } else if up.starts_with("TRACK ") {
            if let Some(prev) = cur.take() {
                entries.push(prev);
            }
            let idx = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse().ok())
                .unwrap_or((entries.len() + 1) as u16);
            if let Some(ref fp) = file_path {
                cur = Some((
                    idx,
                    format!("Track {idx:02}"),
                    artist.clone(),
                    fp.clone(),
                    0.0,
                ));
            }
        } else if up.starts_with("TITLE ") {
            if let Some(t) = val() {
                if let Some(ref mut c) = cur {
                    c.1 = t;
                } else {
                    album = t;
                }
            }
        } else if up.starts_with("PERFORMER ") {
            if let Some(p) = val() {
                if let Some(ref mut c) = cur {
                    c.2 = p;
                } else {
                    artist = p;
                }
            }
        } else if up.starts_with("INDEX 01 ")
            && let Some(ts) = line.split_whitespace().nth(2)
            && let Some(ref mut c) = cur
        {
            let parts: Vec<f64> = ts.split(':').filter_map(|s| s.parse().ok()).collect();
            if parts.len() == 3 {
                c.4 = parts[0] * 60.0 + parts[1] + parts[2] / 75.0;
            }
        }
    }
    if let Some(last) = cur {
        entries.push(last);
    }
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.3.exists())
        .map(|(i, (idx, title, perf, ap, start))| {
            let next_start = entries.get(i + 1).filter(|n| n.3 == *ap).map(|n| n.4);
            let dur = next_start.map(|e| (e - *start).max(1.0)).unwrap_or(240.0);
            Track {
                id: format!("cue-{:x}-{idx:02}", fnv1a_path(cue_path)),
                title: title.clone(),
                album: album.clone(),
                artist: perf.clone(),
                genre: "Lossless".into(),
                duration: dur,
                sample_rate: 44_100,
                bit_depth: 16,
                format: "CUE".into(),
                is_lossy: false,
                is_dsd: false,
                wave: pseudo_waveform_from_file(ap),
                cover_path: find_folder_cover(ap.parent()),
                audio_path: ap.clone(),
            }
        })
        .collect()
}
