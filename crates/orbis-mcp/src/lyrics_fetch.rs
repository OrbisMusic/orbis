//! Lyrics from LRCLIB (public, no key), timed ones first: only those can run as karaoke.

use crate::metadata_online::{get_json, similarity, strip_track_prefix, words};
use orbis_types::{Track, parse_lrc};
use serde::Deserialize;
use std::collections::HashSet;
use std::fmt::Write as _;

/// How far a recording may be from the file's length: the same artist and title, the same artist and part of the title,
/// and a title alone.
const SAME_SONG_SECS: f64 = 15.0;
const PART_OF_TITLE_SECS: f64 = 3.0;
const TITLE_ONLY_SECS: f64 = 2.0;
/// Timings of a recording further off than this may not fit the file.
const SAME_RECORDING_SECS: f64 = 2.0;
/// Names tried for one song.
const MAX_TITLES: usize = 4;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    track_name: Option<String>,
    artist_name: Option<String>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    lyricsfile: Option<String>,
    has_word_sync: bool,
    instrumental: bool,
    duration: Option<f64>,
}

/// Best last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Timing {
    None,
    Lines,
    Words,
}

/// What is known of a file's song: names of rips and downloads hold the artist, a site, a video id and more.
struct Song {
    artist: String,
    titles: Vec<String>,
    /// The title as it is, in folded words between spaces.
    said: String,
    duration: f64,
}

impl Song {
    fn new(artist: &str, title: &str, duration: f64) -> Self {
        let artist = artist.trim();
        let unknown = artist.eq_ignore_ascii_case("Unknown Artist") || artist.eq_ignore_ascii_case("Various Artists");
        let mut titles = names(title);
        titles.truncate(MAX_TITLES);
        if titles.is_empty() {
            titles.push(title.trim().to_string());
        }
        let artist = if unknown { String::new() } else { lead_artist(artist) };
        Self { artist, titles, said: format!(" {} ", words(title).join(" ")), duration }
    }

    /// The searches to make, in order, until one finds timed lyrics.
    fn searches(&self) -> Vec<Vec<(&'static str, String)>> {
        let mut out: Vec<_> = Vec::new();
        if !self.artist.is_empty() {
            out.extend(self.titles.iter().map(|t| vec![("track_name", t.clone()), ("artist_name", self.artist.clone())]));
        }
        if self.titles.len() > 1 {
            // "Artist - Title": together they find the song among all of that title.
            out.push(vec![("q", self.titles[..2].join(" "))]);
        }
        if self.artist.is_empty() {
            out.extend(self.titles.iter().map(|t| vec![("track_name", t.clone())]));
        }
        out
    }

    /// Seconds between the record and the file; `None` when it is another song.
    fn distance(&self, r: &Record) -> Option<f64> {
        if r.instrumental {
            return None;
        }
        let by = r.artist_name.as_deref().unwrap_or("").trim();
        let title =
            names(r.track_name.as_deref()?).iter().filter(|n| similarity(n, by) < 2).flat_map(|n| self.titles.iter().map(move |t| similarity(n, t))).max()?;
        let same_artist = (!self.artist.is_empty() && similarity(by, &self.artist) > 0) || self.names_artist(by);
        let limit = match (title, same_artist) {
            (2, true) => SAME_SONG_SECS,
            (1, true) => PART_OF_TITLE_SECS,
            (2, false) if self.artist.is_empty() => TITLE_ONLY_SECS,
            _ => return None,
        };
        if !(self.duration.is_finite() && self.duration > 5.0) {
            return (title == 2 && same_artist).then_some(0.0);
        }
        r.duration.map(|d| (d - self.duration).abs()).filter(|d| *d <= limit)
    }

    /// Whether the file's title names this artist: as one of its parts, or anywhere when the name is long enough to mean it.
    fn names_artist(&self, artist: &str) -> bool {
        let folded = words(artist).join(" ");
        !folded.is_empty() && (self.titles.iter().any(|t| words(t).join(" ") == folded) || (folded.len() >= 5 && self.said.contains(&format!(" {folded} "))))
    }

    /// The best lyrics among `records`: timed ones, of this very recording, by word.
    fn pick(&self, records: Vec<Record>) -> Option<(Timing, String, String)> {
        let mut fit: Vec<(f64, Record)> = records.into_iter().filter_map(|r| Some((self.distance(&r)?, r))).collect();
        fit.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The sort is stable: among equals the closest stays first.
        fit.sort_by_key(|(d, r)| {
            let timing = r.timing();
            std::cmp::Reverse((timing > Timing::None, *d <= SAME_RECORDING_SECS, timing))
        });
        fit.into_iter().find_map(|(_, r)| r.lyrics())
    }
}

impl Record {
    fn timing(&self) -> Timing {
        if self.has_word_sync && self.lyricsfile.is_some() {
            Timing::Words
        } else if filled(self.synced_lyrics.as_deref()).is_some() {
            Timing::Lines
        } else {
            Timing::None
        }
    }

    fn lyrics(self) -> Option<(Timing, String, String)> {
        if self.has_word_sync
            && let Some(lrc) = self.lyricsfile.as_deref().and_then(lyricsfile_to_lrc)
        {
            return Some((Timing::Words, lrc, "LRCLIB Word Synced".into()));
        }
        if let Some(synced) = filled(self.synced_lyrics.as_deref()) {
            return Some((Timing::Lines, synced.into(), "LRCLIB Synced".into()));
        }
        filled(self.plain_lyrics.as_deref()).map(|plain| (Timing::None, plain.into(), "LRCLIB Plain".into()))
    }
}

fn filled(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|s| !s.is_empty())
}

/// A track's lyrics as `(text, source)`: the file's own when they are timed. Untimed ones only give way to the same words
/// with times.
pub(crate) async fn lyrics_for(track: &Track, local: Option<&(String, String)>) -> Option<(String, String)> {
    if let Some(l) = local.filter(|l| parse_lrc(&l.0).synced) {
        return Some(l.clone());
    }
    let found = find(track).await;
    match local {
        Some(l) => found.filter(|(timing, text, _)| *timing > Timing::None && same_words(&l.0, text)).map(|f| (f.1, f.2)).or_else(|| Some(l.clone())),
        None => found.map(|f| (f.1, f.2)),
    }
}

async fn find(track: &Track) -> Option<(Timing, String, String)> {
    if track.title.trim().is_empty() {
        return None;
    }
    let song = Song::new(&track.artist, &track.title, track.duration);
    let mut untimed = None;
    for search in song.searches() {
        let query: Vec<(&str, &str)> = search.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let Some(records) = get_json("https://lrclib.net/api/search", &query).await.and_then(|v| serde_json::from_value(v).ok()) else { continue };
        match song.pick(records) {
            Some(f) if f.0 > Timing::None => return Some(f),
            f => untimed = untimed.or(f),
        }
    }
    if untimed.is_none() && !song.artist.is_empty() {
        // LRCLIB may ask other sources for an exact name that it does not hold.
        let secs = format!("{:.0}", track.duration);
        let mut query = vec![("track_name", song.titles[0].as_str()), ("artist_name", &song.artist), ("duration", &secs)];
        if track.has_album() {
            query.push(("album_name", track.album.trim()));
        }
        let record = get_json("https://lrclib.net/api/get", &query).await.and_then(|v| serde_json::from_value(v).ok());
        return song.pick(record.into_iter().collect());
    }
    untimed
}

/// "A ft. B", "A, B" and "A & B" are filed under any of them; the first is enough to search by.
fn lead_artist(artist: &str) -> String {
    let lead = artist.split([',', ';', '&', '/']).next().unwrap_or(artist);
    let lead: Vec<&str> = lead.split_whitespace().take_while(|w| !is_featuring(w)).collect();
    if lead.is_empty() { artist.to_string() } else { lead.join(" ") }
}

fn is_featuring(word: &str) -> bool {
    ["ft", "ft.", "feat", "feat.", "featuring"].iter().any(|f| word.eq_ignore_ascii_case(f))
}

/// The names a title may hold: its parts ("Artist - Title", "Title ｜ Artist") without track number, brackets, guests and
/// site names, then each without what uploaders add at the end.
fn names(raw: &str) -> Vec<String> {
    const ADDED: &[&str] = &[
        "official",
        "mv",
        "m/v",
        "music",
        "video",
        "audio",
        "lyric",
        "lyrics",
        "visualizer",
        "hd",
        "hq",
        "4k",
        "320kbps",
        "vietsub",
        "karaoke",
        "beat",
        "remix",
        "cover",
        "live",
        "remastered",
    ];
    let mut bare = String::new();
    let mut depth = 0_u32;
    for c in strip_track_prefix(raw).chars() {
        match c {
            '(' | '[' | '【' | '「' => depth += 1,
            ')' | ']' | '】' | '」' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            '｜' | '|' | '♫' | '•' | '⧸' => bare.push('\n'),
            '_' => bare.push(' '),
            _ => bare.push(c),
        }
    }
    let mut out: Vec<String> = Vec::new();
    for part in bare.replace(" - ", "\n").replace(" – ", "\n").replace(" — ", "\n").split('\n') {
        let mut kept: Vec<&str> = part.split_whitespace().take_while(|w| !is_featuring(w)).collect();
        if kept.iter().any(|w| [".com", ".net", ".vn"].iter().any(|site| w.to_ascii_lowercase().ends_with(site))) {
            continue;
        }
        let whole = kept.join(" ");
        while kept.len() > 1 && kept.last().is_some_and(|w| ADDED.iter().any(|a| w.eq_ignore_ascii_case(a))) {
            kept.pop();
        }
        for name in [whole, kept.join(" ")] {
            if name.chars().any(char::is_alphanumeric) && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// Whether two texts are the lyrics of one song: half the word pairs of the shorter are in the other.
fn same_words(a: &str, b: &str) -> bool {
    let pairs = |text: &str| -> HashSet<(String, String)> {
        let text: String = parse_lrc(text).lines.into_iter().map(|l| l.text + "\n").collect();
        words(&text).windows(2).map(|w| (w[0].clone(), w[1].clone())).collect()
    };
    let (a, b) = (pairs(a), pairs(b));
    let shorter = a.len().min(b.len());
    shorter > 0 && a.intersection(&b).count() * 2 >= shorter
}

/// The word times of LRCLIB's "lyricsfile" as Enhanced LRC, the form Orbis keeps lyrics in.
/// shortcut: reads the YAML as LRCLIB writes it, use a YAML parser when it comes in other shapes (the line times serve till then).
fn lyricsfile_to_lrc(yaml: &str) -> Option<String> {
    #[derive(Default)]
    struct Line {
        text: String,
        start: Option<u64>,
        end: Option<u64>,
        words: Vec<(String, Option<u64>)>,
    }
    let mut lines: Vec<Line> = Vec::new();
    for l in yaml.lines().skip_while(|l| *l != "lines:").skip(1).take_while(|l| l.starts_with([' ', '-'])) {
        if let Some(text) = l.strip_prefix("- text: ") {
            lines.push(Line { text: yaml_text(text)?, ..Default::default() });
            continue;
        }
        let line = lines.last_mut()?;
        if let Some(text) = l.strip_prefix("  - text: ") {
            line.words.push((yaml_text(text)?, None));
        } else if let Some(ms) = l.strip_prefix("    start_ms: ") {
            line.words.last_mut()?.1 = Some(ms.parse().ok()?);
        } else if let Some(ms) = l.strip_prefix("  start_ms: ") {
            line.start = Some(ms.parse().ok()?);
        } else if let Some(ms) = l.strip_prefix("  end_ms: ") {
            line.end = Some(ms.parse().ok()?);
        } else if !l.contains(':') {
            return None;
        }
    }
    let stamp = |ms: u64| format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1_000 % 60, ms % 1_000);
    let clean = |s: &str| s.replace(['<', '>'], "");
    let mut out = String::new();
    for line in lines {
        let _ = write!(out, "[{}]", stamp(line.start?));
        if line.words.is_empty() {
            out.push_str(&clean(&line.text));
        }
        let mut joined = false;
        for (word, start) in &line.words {
            // Syllables of one word follow each other without a space; scripts without spaces have a time for each sign.
            if joined {
                out.push_str(&clean(word));
            } else {
                let _ = write!(out, "<{}>{}", stamp((*start)?), clean(word));
            }
            joined = word.ends_with(|c: char| !c.is_whitespace() && c < '\u{2E80}');
        }
        if let (Some(end), false) = (line.end, line.words.is_empty()) {
            let _ = write!(out, "<{}>", stamp(end));
        }
        out.push('\n');
    }
    out.contains('<').then_some(out)
}

/// One YAML scalar on one line. Double-quoted ones share JSON's escapes, but for a few this gives up on.
fn yaml_text(raw: &str) -> Option<String> {
    if raw.starts_with('"') {
        serde_json::from_str(raw).ok()
    } else if let Some(s) = raw.strip_prefix('\'') {
        Some(s.strip_suffix('\'')?.replace("''", "'"))
    } else {
        // A block scalar goes on over the next lines.
        (!raw.starts_with(['|', '>'])).then(|| raw.to_string())
    }
}

#[cfg(test)]
#[path = "lyrics_fetch_tests.rs"]
mod tests;
