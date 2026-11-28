use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

const MAX_LRC_FILE_BYTES: u64 = 256 * 1024;
const MAX_TXT_FILE_BYTES: u64 = 32 * 1024;

fn read_bounded_regular_text(path: &Path, max_bytes: u64) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > max_bytes {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut raw = String::new();
    file.take(max_bytes + 1).read_to_string(&mut raw).ok()?;
    if raw.len() as u64 > max_bytes {
        return None;
    }
    let clean = raw.trim();
    if clean.is_empty() { None } else { Some(clean.to_string()) }
}

/// Reads local lyrics for an audio file without network access:
///
/// 1. Sibling `.lrc` synced lyric file (highest priority, <= 256 KiB regular file)
/// 2. Embedded audio tag lyrics via `lofty` (ID3 USLT, Vorbis LYRICS/SYNCEDLYRICS, MP4 ©lyr)
/// 3. Sibling `.txt` plain lyrics file (<= 32 KiB regular file)
///
/// Returns `Some((lyrics_text, source_label))`.
pub fn read_local_lyrics(audio_path: &Path) -> Option<(String, String)> {
    let lrc_path = audio_path.with_extension("lrc");
    if let Some(clean) = read_bounded_regular_text(&lrc_path, MAX_LRC_FILE_BYTES) {
        return Some((clean, "Local .lrc".into()));
    }

    if fs::symlink_metadata(audio_path).is_ok_and(|m| m.file_type().is_file())
        && let Ok(probe) = Probe::open(audio_path)
        && let Ok(tagged) = probe.read()
    {
        for tag in tagged.tags() {
            if let Some(item) = tag.get_string(&ItemKey::Lyrics) {
                let clean = item.trim();
                if !clean.is_empty() {
                    return Some((clean.to_string(), "Embedded Tag".into()));
                }
            }
            for item in tag.items() {
                if matches!(item.key(), ItemKey::Unknown(k) if k.eq_ignore_ascii_case("SYNCEDLYRICS") || k.eq_ignore_ascii_case("UNSYNCEDLYRICS") || k.eq_ignore_ascii_case("LYRICS"))
                    && let Some(val) = item.value().text()
                {
                    let clean = val.trim();
                    if !clean.is_empty() {
                        return Some((clean.to_string(), "Embedded Tag".into()));
                    }
                }
            }
        }
    }

    let txt_path = audio_path.with_extension("txt");
    if let Some(clean) = read_bounded_regular_text(&txt_path, MAX_TXT_FILE_BYTES) {
        return Some((clean, "Local .txt".into()));
    }

    None
}
