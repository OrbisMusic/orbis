use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricWord {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricLine {
    pub start_sec: f64,
    pub end_sec: Option<f64>,
    pub text: String,
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ParsedLyrics {
    pub synced: bool,
    pub offset_sec: f64,
    pub lines: Vec<LyricLine>,
}

impl ParsedLyrics {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns the index of the active line at playback position `elapsed_sec`.
    pub fn active_index(&self, elapsed_sec: f64) -> Option<usize> {
        if self.lines.is_empty() || !self.synced {
            return None;
        }
        let t = elapsed_sec + self.offset_sec;
        let mut active = None;
        for (i, line) in self.lines.iter().enumerate() {
            if line.start_sec <= t + 0.04 {
                active = Some(i);
            } else {
                break;
            }
        }
        active
    }

    /// Computes karaoke word highlights `(word_text, fill_0_to_1)` for line `idx` at `elapsed_sec`.
    pub fn karaoke_words(&self, idx: usize, elapsed_sec: f64, track_duration: f64) -> Vec<(String, f32)> {
        let Some(line) = self.lines.get(idx) else { return Vec::new() };
        let t = elapsed_sec + self.offset_sec;
        if !line.words.is_empty() {
            return line
                .words
                .iter()
                .map(|w| {
                    let span = (w.end_sec - w.start_sec).max(0.08);
                    let p = ((t - w.start_sec) / span).clamp(0.0, 1.0) as f32;
                    (w.text.clone(), p)
                })
                .collect();
        }
        let next_start = self
            .lines
            .get(idx + 1)
            .map(|l| l.start_sec)
            .or(line.end_sec)
            .unwrap_or_else(|| (line.start_sec + 4.5).min(track_duration.max(line.start_sec + 1.0)));
        let line_dur = (next_start - line.start_sec).clamp(0.4, 12.0);
        let tokens: Vec<&str> = line.text.split_whitespace().collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let total_chars: usize = tokens.iter().map(|w| w.chars().count().max(1)).sum::<usize>().max(1);
        let elapsed_in_line = (t - line.start_sec).max(0.0);
        let mut cursor = 0.0_f64;
        let mut out = Vec::with_capacity(tokens.len());
        for tok in tokens {
            let weight = tok.chars().count().max(1) as f64 / total_chars as f64;
            let w_dur = (line_dur * weight).max(0.05);
            let p = ((elapsed_in_line - cursor) / w_dur).clamp(0.0, 1.0) as f32;
            cursor += w_dur;
            out.push((tok.to_string(), p));
        }
        out
    }

    /// Line-level progress `0.0..=1.0` for rendering the karaoke progress underline bar.
    pub fn line_progress(&self, idx: usize, elapsed_sec: f64, track_duration: f64) -> f32 {
        let Some(line) = self.lines.get(idx) else { return 0.0 };
        let t = elapsed_sec + self.offset_sec;
        let end = self
            .lines
            .get(idx + 1)
            .map(|l| l.start_sec)
            .or(line.end_sec)
            .unwrap_or_else(|| (line.start_sec + 4.5).min(track_duration.max(line.start_sec + 1.0)));
        ((t - line.start_sec) / (end - line.start_sec).max(0.25)).clamp(0.0, 1.0) as f32
    }
}

const MAX_LRC_BYTES: usize = 256 * 1024;
const MAX_LRC_LINES: usize = 2_000;
const MAX_STAMPS_PER_LINE: usize = 16;
const MAX_WORDS_PER_LINE: usize = 128;

/// Parses standard LRC (`[mm:ss.xx]`), Enhanced LRC (`<mm:ss.xx>word`), or plain unsynced lyrics.
pub fn parse_lrc(raw: &str) -> ParsedLyrics {
    let mut end = raw.len().min(MAX_LRC_BYTES);
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    let bounded = &raw[..end];
    let mut offset_sec = 0.0;
    let mut timed: Vec<LyricLine> = Vec::new();
    let mut plain: Vec<LyricLine> = Vec::new();

    for line in bounded.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(off) = parse_offset_tag(trimmed) {
            offset_sec = off;
            continue;
        }
        let (stamps, body) = extract_line_timestamps(trimmed);
        if stamps.is_empty() {
            if plain.len() < MAX_LRC_LINES && !(trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.contains(':')) {
                plain.push(LyricLine { start_sec: 0.0, end_sec: None, text: trimmed.to_string(), words: Vec::new() });
            }
            continue;
        }
        if timed.len() >= MAX_LRC_LINES {
            continue;
        }
        // An empty timed line is kept: LRC uses it to mark an instrumental break.
        let (clean_text, words) = parse_enhanced_words(body);
        for ts in stamps {
            if timed.len() >= MAX_LRC_LINES {
                break;
            }
            timed.push(LyricLine { start_sec: ts, end_sec: None, text: clean_text.clone(), words: words.clone() });
        }
    }

    if !timed.is_empty() {
        timed.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        for i in 0..timed.len().saturating_sub(1) {
            let next_start = timed[i + 1].start_sec;
            timed[i].end_sec = Some(next_start);
            if let Some(last_w) = timed[i].words.last_mut()
                && last_w.end_sec.is_infinite()
            {
                last_w.end_sec = next_start.max(last_w.start_sec + 0.15);
            }
        }
        if let Some(w) = timed.last_mut().and_then(|l| l.words.last_mut()).filter(|w| w.end_sec.is_infinite()) {
            w.end_sec = w.start_sec + 0.45;
        }
        ParsedLyrics { synced: true, offset_sec, lines: timed }
    } else {
        ParsedLyrics { synced: false, offset_sec: 0.0, lines: plain }
    }
}

fn parse_offset_tag(line: &str) -> Option<f64> {
    let inner = line.strip_prefix("[offset:")?.strip_suffix(']')?.trim();
    let ms = inner.parse::<f64>().ok()?;
    ms.is_finite().then(|| (ms / 1000.0).clamp(-300.0, 300.0))
}

fn extract_line_timestamps(mut s: &str) -> (Vec<f64>, &str) {
    let mut stamps = Vec::new();
    while let Some(rest) = s.strip_prefix('[') {
        let Some(end) = rest.find(']') else { break };
        if let Some(ts) = parse_mm_ss(&rest[..end]) {
            if stamps.len() < MAX_STAMPS_PER_LINE {
                stamps.push(ts);
            }
            s = rest[end + 1..].trim_start();
        } else {
            break;
        }
    }
    (stamps, s.trim())
}

/// A closing stamp (`word<mm:ss.xx>`) ends the last word; without one its end stays infinite, for the caller to set.
fn parse_enhanced_words(body: &str) -> (String, Vec<LyricWord>) {
    if !body.contains('<') {
        return (body.trim().to_string(), Vec::new());
    }
    let mut words: Vec<LyricWord> = Vec::new();
    let mut rest = body;
    let mut clean_parts = Vec::new();
    while let Some(open) = rest.find('<') {
        let before = rest[..open].trim();
        if !before.is_empty() {
            clean_parts.push(before.to_string());
        }
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('>') else { break };
        let tag = &after_open[..close];
        let after_close = &after_open[close + 1..];
        let next_open = after_close.find('<').unwrap_or(after_close.len());
        let chunk = after_close[..next_open].trim();
        if let Some(ts) = parse_mm_ss(tag)
            && words.len() < MAX_WORDS_PER_LINE
        {
            if let Some(prev) = words.last_mut().filter(|w| w.end_sec.is_infinite()) {
                prev.end_sec = ts.max(prev.start_sec + 0.08);
            }
            if !chunk.is_empty() {
                words.push(LyricWord { start_sec: ts, end_sec: f64::INFINITY, text: chunk.to_string() });
                clean_parts.push(chunk.to_string());
            }
        }
        rest = &after_close[next_open..];
    }
    let tail = rest.trim();
    if !tail.is_empty() {
        clean_parts.push(tail.to_string());
    }
    if words.is_empty() { (body.trim().to_string(), Vec::new()) } else { (clean_parts.join(" "), words) }
}

fn parse_mm_ss(raw: &str) -> Option<f64> {
    let (m_str, s_str) = raw.trim().split_once(':')?;
    let mins: f64 = m_str.parse().ok()?;
    let secs: f64 = s_str.parse().ok()?;
    let total = mins * 60.0 + secs;
    if mins.is_finite() && secs.is_finite() && mins >= 0.0 && secs >= 0.0 && total.is_finite() && total <= 86_400.0 { Some(total) } else { None }
}
