use crate::scanner::{SUPPORTED_EXTS, find_folder_cover, fnv1a_path, pseudo_waveform_from_file};
use orbis_types::Track;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const MAX_CUE_BYTES: u64 = 1_048_576;

pub(crate) fn resolve_safe_cue_audio(dir: &Path, raw_name: &str) -> Option<PathBuf> {
    let mut comps = Path::new(raw_name).components();
    let Some(Component::Normal(name)) = comps.next() else { return None; };
    if comps.next().is_some() {
        return None;
    }
    let candidate = dir.join(name);
    let ext = candidate.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)?;
    if !SUPPORTED_EXTS.contains(&ext.as_str()) {
        return None;
    }
    if !fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_file()) {
        return None;
    }
    let dir_canon = fs::canonicalize(dir).ok()?;
    let file_canon = fs::canonicalize(&candidate).ok()?;
    file_canon.starts_with(&dir_canon).then_some(candidate)
}

pub(crate) fn parse_cue_index_secs(ts: &str) -> Option<f64> {
    let mut parts = ts.split(':');
    let mins: u32 = parts.next()?.parse().ok()?;
    let secs: u8 = parts.next()?.parse().ok()?;
    let frames: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || secs >= 60 || frames >= 75 || mins > 10_000 {
        return None;
    }
    Some(f64::from(mins) * 60.0 + f64::from(secs) + f64::from(frames) / 75.0)
}

pub(crate) fn parse_cue_tracks(cue_path: &Path, max_tracks: usize) -> Vec<Track> {
    if max_tracks == 0
        || !fs::symlink_metadata(cue_path).is_ok_and(|m| m.file_type().is_file() && m.len() <= MAX_CUE_BYTES)
    {
        return Vec::new();
    }
    let Ok(f) = File::open(cue_path) else { return Vec::new() };
    let mut raw = String::new();
    if f.take(MAX_CUE_BYTES + 1).read_to_string(&mut raw).is_err() || raw.len() as u64 > MAX_CUE_BYTES {
        return Vec::new();
    }
    let dir = cue_path.parent().unwrap_or_else(|| Path::new("."));
    let (mut album, mut artist, mut file_path) = ("Cue Album".to_string(), "Unknown Artist".to_string(), None);
    let mut entries: Vec<(u16, String, String, PathBuf, f64)> = Vec::new();
    let mut cur: Option<(u16, String, String, PathBuf, f64)> = None;
    for line in raw.lines().map(str::trim) {
        let up = line.to_ascii_uppercase();
        let val = || line.find('"').and_then(|s| line[s + 1..].find('"').map(|e| line[s + 1..s + 1 + e].to_string()));
        if up.starts_with("FILE ") {
            file_path = val().and_then(|f| resolve_safe_cue_audio(dir, &f));
        } else if up.starts_with("TRACK ") {
            if let Some(prev) = cur.take() {
                entries.push(prev);
                if entries.len() >= max_tracks { break; }
            }
            let idx = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or((entries.len() + 1) as u16);
            if let Some(ref fp) = file_path {
                cur = Some((idx, format!("Track {idx:02}"), artist.clone(), fp.clone(), 0.0));
            }
        } else if up.starts_with("TITLE ") {
            if let Some(t) = val() { if let Some(ref mut c) = cur { c.1 = t; } else { album = t; } }
        } else if up.starts_with("PERFORMER ") {
            if let Some(p) = val() { if let Some(ref mut c) = cur { c.2 = p; } else { artist = p; } }
        } else if up.starts_with("INDEX 01 ")
            && let Some(ts) = line.split_whitespace().nth(2)
            && let Some(secs) = parse_cue_index_secs(ts)
            && let Some(ref mut c) = cur
        {
            c.4 = secs;
        }
    }
    if entries.len() < max_tracks && let Some(last) = cur { entries.push(last); }
    entries.iter().enumerate().map(|(i, (idx, title, perf, ap, start))| {
        let next_start = entries.get(i + 1).filter(|n| n.3 == *ap).map(|n| n.4);
        let dur = next_start.map(|e| (e - *start).max(1.0)).unwrap_or(240.0);
        Track {
            id: format!("cue-{:x}-{idx:02}", fnv1a_path(cue_path)),
            title: title.clone(), album: album.clone(), artist: perf.clone(), genre: "Lossless".into(),
            duration: dur, sample_rate: 44_100, bit_depth: 16, format: "CUE".into(),
            is_lossy: false, is_dsd: false, wave: pseudo_waveform_from_file(ap),
            cover_path: find_folder_cover(ap.parent()), audio_path: ap.clone(),
        }
    }).collect()
}
