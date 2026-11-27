use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::mp4::{Mp4Codec, Mp4File};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use orbis_types::Track;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

const SUPPORTED_EXTS: &[&str] = &["flac", "wav", "aiff", "aif", "m4a", "mp3", "ogg", "caf", "dsf", "dff"];

/// Scans up to `max_files` audio tracks recursively without following symlinks (including `.dsf`/`.dff`/`.cue`).
pub fn scan_music_folder(root: &Path, max_files: usize) -> Vec<Track> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if found.len() >= max_files {
                return found;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase) else {
                continue;
            };
            if ext == "cue" {
                let remaining = max_files.saturating_sub(found.len());
                for t in parse_cue_tracks(&path, remaining) {
                    if found.len() < max_files {
                        found.push(t);
                    }
                }
                continue;
            }
            if !SUPPORTED_EXTS.contains(&ext.as_str()) {
                continue;
            }
            if let Some(track) = read_track_metadata(&path, &ext) {
                found.push(track);
            }
        }
    }
    found
}

fn classify_m4a(path: &Path) -> (String, bool) {
    let Ok(mut file) = File::open(path) else {
        return ("M4A".into(), true);
    };
    let opts = ParseOptions::new().read_tags(false);
    match Mp4File::read_from(&mut file, opts) {
        Ok(mp4) => match mp4.properties().codec() {
            Mp4Codec::ALAC => ("ALAC".into(), false),
            Mp4Codec::FLAC => ("FLAC".into(), false),
            Mp4Codec::AAC => ("AAC".into(), true),
            Mp4Codec::MP3 => ("MP3".into(), true),
            _ => ("M4A".into(), true),
        },
        Err(_) => ("M4A".into(), true),
    }
}

/// Reads metadata and audio properties for a single supported local audio file.
pub fn read_track_from_path(path: &Path) -> Option<Track> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !SUPPORTED_EXTS.contains(&ext.as_str()) { return None; }
    read_track_metadata(path, &ext)
}

fn read_track_metadata(path: &Path, ext: &str) -> Option<Track> {
    if matches!(ext, "dsf" | "dff") {
        return read_dsd_metadata(path, ext);
    }
    let file_stem = path.file_stem()?.to_string_lossy().to_string();
    let (format, is_lossy) = if ext == "m4a" {
        classify_m4a(path)
    } else {
        (ext.to_uppercase(), matches!(ext, "mp3" | "ogg"))
    };

    let mut title = file_stem;
    let mut artist = String::from("Unknown Artist");
    let mut album = String::from("Local Library");
    let mut genre = String::new();
    let mut duration = 180.0_f64;
    let mut sample_rate = 44_100_u32;
    let mut bit_depth = 16_u8;

    if let Ok(tagged) = Probe::open(path).and_then(Probe::read) {
        let props = tagged.properties();
        let secs = props.duration().as_secs_f64();
        if secs.is_finite() && secs > 0.5 {
            duration = secs;
        }
        if let Some(sr) = props.sample_rate() {
            sample_rate = sr;
        }
        if let Some(bd) = props.bit_depth() {
            bit_depth = bd;
        }
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(v) = tag.title() && !v.trim().is_empty() {
                title = v.into_owned();
            }
            if let Some(v) = tag.artist() && !v.trim().is_empty() {
                artist = v.into_owned();
            }
            if let Some(v) = tag.album() && !v.trim().is_empty() {
                album = v.into_owned();
            }
            if let Some(v) = tag.genre() && !v.trim().is_empty() {
                genre = v.into_owned();
            }
        }
    }

    let id = format!("local-{:x}", fnv1a_path(path));
    Some(Track {
        id,
        title,
        album,
        artist,
        genre,
        duration,
        sample_rate,
        bit_depth,
        format,
        is_lossy,
        is_dsd: false,
        wave: pseudo_waveform_from_file(path),
        cover_path: find_folder_cover(path.parent()),
        audio_path: path.to_path_buf(),
    })
}

fn find_folder_cover(dir: Option<&Path>) -> Option<std::path::PathBuf> {
    let dir = dir?;
    for candidate in ["cover.png", "cover.jpg", "folder.jpg", "front.jpg", "artwork.png"] {
        let p = dir.join(candidate);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) {
            return Some(p);
        }
    }
    None
}

fn fnv1a_path(path: &Path) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for b in path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn pseudo_waveform_from_file(path: &Path) -> Vec<u8> {
    // shortcut: fast byte-entropy preview until background AnalysisCoordinator writes full EBU R128 waveform.
    let mut buf = [0_u8; 512];
    let mut f = fs::File::open(path).ok();
    let n = f.as_mut().and_then(|h| h.read(&mut buf).ok()).unwrap_or(0);
    (0..144)
        .map(|i| {
            let b = if n > 0 { buf[(i * 7) % n] } else { ((i * 37) % 200) as u8 };
            b.clamp(28, 240)
        })
        .collect()
}

fn read_dsd_metadata(path: &Path, ext: &str) -> Option<Track> {
    let mut f = File::open(path).ok()?;
    let mut hdr = [0_u8; 96];
    let n = f.read(&mut hdr).ok()?;
    if n < 60 { return None; }
    let dsd_rate = if ext == "dsf" && &hdr[0..4] == b"DSD " {
        u32::from_le_bytes(hdr[56..60].try_into().ok()?)
    } else {
        2_822_400
    };
    let mult = (dsd_rate / 44_100).max(64);
    let file_bytes = f.metadata().ok().map(|m| m.len()).unwrap_or(0);
    let dur = (file_bytes as f64 / ((f64::from(dsd_rate.max(1)) / 8.0) * 2.0)).max(1.0);
    let title = path.file_stem()?.to_string_lossy().to_string();
    let album = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "DSD Album".into());
    Some(Track {
        id: format!("local-{:x}", fnv1a_path(path)),
        title,
        album,
        artist: "DSD Master".into(),
        genre: "Audiophile".into(),
        duration: dur,
        sample_rate: dsd_rate,
        bit_depth: 1,
        format: format!("DSD{mult}"),
        is_lossy: false,
        is_dsd: true,
        wave: pseudo_waveform_from_file(path),
        cover_path: find_folder_cover(path.parent()),
        audio_path: path.to_path_buf(),
    })
}

const MAX_CUE_BYTES: u64 = 1_048_576;

fn resolve_safe_cue_audio(dir: &Path, raw_name: &str) -> Option<std::path::PathBuf> {
    let mut comps = Path::new(raw_name).components();
    let Some(std::path::Component::Normal(name)) = comps.next() else { return None; };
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

fn parse_cue_index_secs(ts: &str) -> Option<f64> {
    let mut parts = ts.split(':');
    let mins: u32 = parts.next()?.parse().ok()?;
    let secs: u8 = parts.next()?.parse().ok()?;
    let frames: u8 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || secs >= 60 || frames >= 75 || mins > 10_000 {
        return None;
    }
    Some(f64::from(mins) * 60.0 + f64::from(secs) + f64::from(frames) / 75.0)
}

fn parse_cue_tracks(cue_path: &Path, max_tracks: usize) -> Vec<Track> {
    if max_tracks == 0 || !fs::symlink_metadata(cue_path).is_ok_and(|m| m.file_type().is_file() && m.len() <= MAX_CUE_BYTES) {
        return Vec::new();
    }
    let Ok(f) = File::open(cue_path) else { return Vec::new() };
    let mut raw = String::new();
    if f.take(MAX_CUE_BYTES + 1).read_to_string(&mut raw).is_err() || raw.len() as u64 > MAX_CUE_BYTES {
        return Vec::new();
    }
    let dir = cue_path.parent().unwrap_or_else(|| Path::new("."));
    let (mut album, mut artist, mut file_path) = ("Cue Album".to_string(), "Unknown Artist".to_string(), None);
    let mut entries: Vec<(u16, String, String, std::path::PathBuf, f64)> = Vec::new();
    let mut cur: Option<(u16, String, String, std::path::PathBuf, f64)> = None;
    for line in raw.lines().map(str::trim) {
        let up = line.to_ascii_uppercase();
        let val = || line.find('"').and_then(|s| line[s + 1..].find('"').map(|e| line[s + 1..s + 1 + e].to_string()));
        if up.starts_with("FILE ") {
            file_path = val().and_then(|f| resolve_safe_cue_audio(dir, &f));
        } else if up.starts_with("TRACK ") {
            if let Some(prev) = cur.take() {
                entries.push(prev);
                if entries.len() >= max_tracks {
                    break;
                }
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
