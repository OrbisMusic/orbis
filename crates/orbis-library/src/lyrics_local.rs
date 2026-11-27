use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use std::fs;
use std::path::Path;

/// Reads local lyrics for an audio file without network access:
/// 1) Sibling `.lrc` synced lyric file (highest priority)
/// 2) Embedded audio tag lyrics via `lofty` (ID3 USLT, Vorbis LYRICS/SYNCEDLYRICS, MP4 ©lyr)
/// 3) Sibling `.txt` plain lyrics file
/// Returns `Some((lyrics_text, source_label))`.
pub fn read_local_lyrics(audio_path: &Path) -> Option<(String, String)> {
    let lrc_path = audio_path.with_extension("lrc");
    if lrc_path.is_file()
        && let Ok(raw) = fs::read_to_string(&lrc_path)
    {
        let clean = raw.trim();
        if !clean.is_empty() {
            return Some((clean.to_string(), "Local .lrc".into()));
        }
    }

    if audio_path.is_file()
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
    if txt_path.is_file()
        && let Ok(raw) = fs::read_to_string(&txt_path)
    {
        let clean = raw.trim();
        if !clean.is_empty() && clean.len() < 32_000 {
            return Some((clean.to_string(), "Local .txt".into()));
        }
    }

    None
}
