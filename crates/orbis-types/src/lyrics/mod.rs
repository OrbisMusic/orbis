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
    pub fn karaoke_words(
        &self,
        idx: usize,
        elapsed_sec: f64,
        track_duration: f64,
    ) -> Vec<(String, f32)> {
        let Some(line) = self.lines.get(idx) else {
            return Vec::new();
        };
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
            .unwrap_or_else(|| {
                (line.start_sec + 4.5).min(track_duration.max(line.start_sec + 1.0))
            });
        let line_dur = (next_start - line.start_sec).clamp(0.4, 12.0);
        let tokens: Vec<&str> = line.text.split_whitespace().collect();
        if tokens.is_empty() {
            return Vec::new();
        }
        let total_chars: usize = tokens
            .iter()
            .map(|w| w.chars().count().max(1))
            .sum::<usize>()
            .max(1);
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
        let Some(line) = self.lines.get(idx) else {
            return 0.0;
        };
        let t = elapsed_sec + self.offset_sec;
        let end = self
            .lines
            .get(idx + 1)
            .map(|l| l.start_sec)
            .or(line.end_sec)
            .unwrap_or_else(|| {
                (line.start_sec + 4.5).min(track_duration.max(line.start_sec + 1.0))
            });
        ((t - line.start_sec) / (end - line.start_sec).max(0.25)).clamp(0.0, 1.0) as f32
    }
}

mod parse;
pub use parse::parse_lrc;
