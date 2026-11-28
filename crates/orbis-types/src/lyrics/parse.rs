use super::{LyricLine, LyricWord, ParsedLyrics};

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
            if plain.len() < MAX_LRC_LINES
                && !(trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.contains(':'))
            {
                plain.push(LyricLine {
                    start_sec: 0.0,
                    end_sec: None,
                    text: trimmed.to_string(),
                    words: Vec::new(),
                });
            }
            continue;
        }
        if timed.len() >= MAX_LRC_LINES {
            continue;
        }
        let (clean_text, words) = parse_enhanced_words(body);
        if clean_text.is_empty() {
            continue;
        }
        for ts in stamps {
            if timed.len() >= MAX_LRC_LINES {
                break;
            }
            timed.push(LyricLine {
                start_sec: ts,
                end_sec: None,
                text: clean_text.clone(),
                words: words.clone(),
            });
        }
    }

    if !timed.is_empty() {
        timed.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));
        for i in 0..timed.len().saturating_sub(1) {
            let next_start = timed[i + 1].start_sec;
            timed[i].end_sec = Some(next_start);
            if let Some(last_w) = timed[i].words.last_mut() {
                last_w.end_sec = next_start.max(last_w.start_sec + 0.15);
            }
        }
        ParsedLyrics {
            synced: true,
            offset_sec,
            lines: timed,
        }
    } else {
        ParsedLyrics {
            synced: false,
            offset_sec: 0.0,
            lines: plain,
        }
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
        let Some(close) = after_open.find('>') else {
            break;
        };
        let tag = &after_open[..close];
        let after_close = &after_open[close + 1..];
        let next_open = after_close.find('<').unwrap_or(after_close.len());
        let chunk = after_close[..next_open].trim();
        if let Some(ts) = parse_mm_ss(tag)
            && !chunk.is_empty()
            && words.len() < MAX_WORDS_PER_LINE
        {
            if let Some(prev) = words.last_mut() {
                prev.end_sec = ts.max(prev.start_sec + 0.08);
            }
            words.push(LyricWord {
                start_sec: ts,
                end_sec: ts + 0.45,
                text: chunk.to_string(),
            });
            clean_parts.push(chunk.to_string());
        }
        rest = &after_close[next_open..];
    }
    let tail = rest.trim();
    if !tail.is_empty() {
        clean_parts.push(tail.to_string());
    }
    if words.is_empty() {
        (body.trim().to_string(), Vec::new())
    } else {
        (clean_parts.join(" "), words)
    }
}

fn parse_mm_ss(raw: &str) -> Option<f64> {
    let (m_str, s_str) = raw.trim().split_once(':')?;
    let mins: f64 = m_str.parse().ok()?;
    let secs: f64 = s_str.parse().ok()?;
    let total = mins * 60.0 + secs;
    if mins.is_finite()
        && secs.is_finite()
        && mins >= 0.0
        && secs >= 0.0
        && total.is_finite()
        && total <= 86_400.0
    {
        Some(total)
    } else {
        None
    }
}
