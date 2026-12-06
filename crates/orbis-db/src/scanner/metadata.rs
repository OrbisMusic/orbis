use super::SUPPORTED_EXTS;
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::mp4::{Mp4Codec, Mp4File};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use orbis_types::{Track, track_id_for_path};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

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
/// Uppercases the first letter of every word ("vô hình (remix)" -> "Vô Hình (Remix)").
/// Unicode-aware; the rest of each word is left as-is so "DJ" or "iPhone"-style casing survives.
pub fn capitalize_words(s: &mut String) {
    let mut out = String::with_capacity(s.len());
    let mut at_word_start = true;
    for c in s.chars() {
        if c.is_whitespace() {
            at_word_start = true;
            out.push(c);
        } else if at_word_start && c.is_alphanumeric() {
            out.extend(c.to_uppercase());
            at_word_start = false;
        } else {
            // Leading punctuation like "(" or "\"" keeps us waiting for the word's first letter.
            if c.is_alphanumeric() {
                at_word_start = false;
            }
            out.push(c);
        }
    }
    *s = out;
}

/// Every genre frame/value, split on ';' (plus the user's extra separators), trimmed and de-duplicated
/// (case-insensitive), joined as "A; B".
fn join_genres<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut out: Vec<&str> = Vec::new();
    for g in values.flat_map(crate::separators::split_values) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(g)) {
            out.push(g);
        }
    }
    out.join("; ")
}

/// A tag-parser panic on one corrupt file must only drop that file, not its whole scan chunk.
pub(super) fn read_track_guarded(path: &Path, ext: &str) -> Option<Track> {
    std::panic::catch_unwind(|| read_track_metadata(path, ext)).ok().flatten()
}

pub fn read_track_from_path(path: &Path) -> Option<Track> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !SUPPORTED_EXTS.contains(&ext.as_str()) {
        return None;
    }
    read_track_guarded(path, &ext)
}

fn read_track_metadata(path: &Path, ext: &str) -> Option<Track> {
    if matches!(ext, "dsf" | "dff") {
        return read_dsd_metadata(path, ext);
    }
    let file_stem = path.file_stem()?.to_string_lossy().to_string();
    let (format, is_lossy) = if ext == "m4a" { classify_m4a(path) } else { (ext.to_uppercase(), matches!(ext, "mp3" | "ogg")) };

    let mut title = file_stem;
    let mut artist = String::from("Unknown Artist");
    let mut album = String::from("Local Library");
    let mut genre = String::new();
    let mut duration = 180.0_f64;
    let mut sample_rate = 44_100_u32;
    let mut bit_depth = 16_u8;

    // Embedded pictures are never used here (the cover is the folder file): skip reading their bytes, MBs per file at 1M tracks.
    if let Ok(tagged) = Probe::open(path).and_then(|p| p.options(ParseOptions::new().read_cover_art(false)).read()) {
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
            if let Some(v) = tag.title()
                && !v.trim().is_empty()
            {
                title = v.into_owned();
            }
            if let Some(v) = tag.artist()
                && !v.trim().is_empty()
            {
                artist = v.into_owned();
            }
            if let Some(v) = tag.album()
                && !v.trim().is_empty()
            {
                album = v.into_owned();
            }
            genre = join_genres(tag.get_strings(&ItemKey::Genre));
        }
    }

    capitalize_words(&mut title);
    let id = track_id_for_path(path);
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

pub(crate) fn find_folder_cover(dir: Option<&Path>) -> Option<std::path::PathBuf> {
    let dir = dir?;
    for candidate in ["cover.png", "cover.jpg", "folder.jpg", "front.jpg", "artwork.png"] {
        let p = dir.join(candidate);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) {
            return Some(p);
        }
    }
    None
}

pub(crate) fn pseudo_waveform_from_file(path: &Path) -> Vec<u8> {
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
    if n < 60 {
        return None;
    }
    let dsd_rate = if ext == "dsf" && &hdr[0..4] == b"DSD " { u32::from_le_bytes(hdr[56..60].try_into().ok()?) } else { 2_822_400 };
    let mult = (dsd_rate / 44_100).max(64);
    let file_bytes = f.metadata().ok().map(|m| m.len()).unwrap_or(0);
    let dur = (file_bytes as f64 / ((f64::from(dsd_rate.max(1)) / 8.0) * 2.0)).max(1.0);
    let mut title = path.file_stem()?.to_string_lossy().to_string();
    let mut artist = String::from("Unknown Artist");
    let mut album = path.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "DSD Album".into());
    let mut genre = String::from("Audiophile");
    if ext == "dsf"
        && let Ok(Some(tag)) = crate::dsf_id3::read_dsf_id3v2(path)
    {
        if let Some(v) = tag.title().filter(|s| !s.trim().is_empty()) {
            title = v.into_owned();
        }
        if let Some(v) = tag.artist().filter(|s| !s.trim().is_empty()) {
            artist = v.into_owned();
        }
        if let Some(v) = tag.album().filter(|s| !s.trim().is_empty()) {
            album = v.into_owned();
        }
        if let Some(gs) = tag.genres() {
            let joined = join_genres(gs);
            if !joined.is_empty() {
                genre = joined;
            }
        }
    }
    capitalize_words(&mut title);
    Some(Track {
        id: track_id_for_path(path),
        title,
        album,
        artist,
        genre,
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{capitalize_words, join_genres};

    #[test]
    fn genres_from_frames_and_semicolons_are_joined_once() {
        assert_eq!(join_genres(["Jazz; Bossa Nova", "jazz", " Latin "].into_iter()), "Jazz; Bossa Nova; Latin");
        assert_eq!(join_genres(std::iter::empty()), "");
    }

    #[test]
    fn capitalize_words_handles_unicode_and_punctuation() {
        for (i, o) in [
            ("vô hình", "Vô Hình"),
            ("ánh  trăng", "Ánh  Trăng"),
            ("đã (remix)", "Đã (Remix)"),
            ("DJ mix", "DJ Mix"),
            ("1 love", "1 Love"),
            ("rock-n-roll", "Rock-n-roll"),
            ("", ""),
        ] {
            let mut s = i.to_string();
            capitalize_words(&mut s);
            assert_eq!(s, o);
        }
    }
}
