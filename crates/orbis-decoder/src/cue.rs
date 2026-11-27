use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct CueTrack {
    pub index: u16,
    pub title: String,
    pub performer: String,
    pub album: String,
    pub audio_path: PathBuf,
    pub start_secs: f64,
    pub end_secs: Option<f64>,
}

/// Parses a standard `.cue` sheet (CD-DA 75 frames/sec `mm:ss:ff`) into virtual track slices.
pub fn parse_cue_sheet(content: &str, cue_dir: &Path) -> Vec<CueTrack> {
    let mut album_title = String::from("Cue Album");
    let mut album_performer = String::from("Unknown Artist");
    let mut current_file: Option<PathBuf> = None;
    let mut tracks: Vec<CueTrack> = Vec::new();
    let mut cur: Option<CueTrack> = None;

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("FILE ") {
            if let Some(fname) = extract_quoted_or_second(line) {
                let base = fname.rsplit(['/', '\\']).next().unwrap_or("");
                if !base.is_empty() && base != "." && base != ".." {
                    current_file = Some(cue_dir.join(base));
                }
            }
        } else if upper.starts_with("TRACK ") {
            if let Some(prev) = cur.take() {
                tracks.push(prev);
            }
            let num = line
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or((tracks.len() + 1) as u16);
            cur = Some(CueTrack {
                index: num,
                title: format!("Track {num:02}"),
                performer: album_performer.clone(),
                album: album_title.clone(),
                audio_path: current_file.clone().unwrap_or_default(),
                start_secs: 0.0,
                end_secs: None,
            });
        } else if upper.starts_with("TITLE ") {
            if let Some(val) = extract_quoted_or_second(line) {
                if let Some(ref mut tr) = cur {
                    tr.title = val;
                } else {
                    album_title = val;
                }
            }
        } else if upper.starts_with("PERFORMER ") {
            if let Some(val) = extract_quoted_or_second(line) {
                if let Some(ref mut tr) = cur {
                    tr.performer = val;
                } else {
                    album_performer = val;
                }
            }
        } else if upper.starts_with("INDEX 01 ") {
            if let Some(ts) = line.split_whitespace().nth(2)
                && let Some(secs) = parse_cue_timestamp(ts)
                && let Some(ref mut tr) = cur
            {
                tr.start_secs = secs;
            }
        }
    }
    if let Some(last) = cur {
        tracks.push(last);
    }

    for i in 0..tracks.len().saturating_sub(1) {
        if tracks[i].audio_path == tracks[i + 1].audio_path
            && tracks[i + 1].start_secs >= tracks[i].start_secs
        {
            tracks[i].end_secs = Some(tracks[i + 1].start_secs);
        }
    }
    tracks
}

fn parse_cue_timestamp(ts: &str) -> Option<f64> {
    let mut parts = ts.split(':');
    let mins: u32 = parts.next()?.parse().ok()?;
    let secs: u8 = parts.next()?.parse().ok()?;
    let frames: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || secs >= 60 || frames >= 75 || mins > 10_000 {
        return None;
    }
    Some(f64::from(mins) * 60.0 + f64::from(secs) + f64::from(frames) / 75.0)
}

fn extract_quoted_or_second(line: &str) -> Option<String> {
    if let Some(start) = line.find('"')
        && let Some(end) = line[start + 1..].find('"')
    {
        return Some(line[start + 1..start + 1 + end].to_string());
    }
    line.split_whitespace().nth(1).map(str::to_string)
}
