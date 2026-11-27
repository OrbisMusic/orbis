use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use orbis_types::Track;
use std::fs;
use std::io::Read;
use std::path::Path;

const SUPPORTED_EXTS: &[&str] = &["flac", "wav", "aiff", "aif", "m4a", "mp3", "ogg", "dsf", "dff"];

/// Scans up to `max_files` audio tracks recursively from a local directory.
pub fn scan_music_folder(root: &Path, max_files: usize) -> Vec<Track> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if found.len() >= max_files {
                return found;
            }
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase) else {
                continue;
            };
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

fn read_track_metadata(path: &Path, ext: &str) -> Option<Track> {
    let file_stem = path.file_stem()?.to_string_lossy().to_string();
    let is_dsd = matches!(ext, "dsf" | "dff");
    let is_lossy = matches!(ext, "mp3" | "ogg");

    let mut title = file_stem.clone();
    let mut artist = String::from("Unknown Artist");
    let mut album = String::from("Local Library");
    let mut genre = String::from("Lossless");
    let mut duration = 180.0_f64;
    let mut sample_rate = if is_dsd { 2_822_400 } else { 44_100 };
    let mut bit_depth = if is_dsd { 1 } else { 16 };

    if let Ok(tagged) = Probe::open(path).and_then(Probe::read) {
        let props = tagged.properties();
        let secs = props.duration().as_secs_f64();
        if secs > 0.5 {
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
        format: ext.to_uppercase(),
        is_lossy,
        is_dsd,
        wave: pseudo_waveform_from_file(path),
        cover_path: find_folder_cover(path.parent()),
        audio_path: path.to_path_buf(),
    })
}

fn find_folder_cover(dir: Option<&Path>) -> Option<std::path::PathBuf> {
    let dir = dir?;
    for candidate in ["cover.png", "cover.jpg", "folder.jpg", "front.jpg", "artwork.png"] {
        let p = dir.join(candidate);
        if p.exists() {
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
    // shortcut: samples file byte entropy for instant import preview, upgrade to full EBU R128 decode in Phase 2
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
