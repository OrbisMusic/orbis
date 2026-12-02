use crate::tempo_key::TempoKey;
use orbis_types::PlayHistoryEntry;

/// Packs one track's measurements into the raw `EMBEDDING_DIM` vector stored in the DB.
pub fn embed(mel: &[f32], spectral: &[f32; 8], tk: &TempoKey, lufs: f32, lra: f32, dr: Option<f32>) -> Vec<f32> {
    let felt_bpm = tk.bpm.map_or(0.0, |mut b| {
        // Half/double-time detections describe the same groove: fold into one octave.
        while b < 80.0 {
            b *= 2.0;
        }
        while b >= 160.0 {
            b /= 2.0;
        }
        b
    });
    let sum: f32 = tk.chroma.iter().sum();
    let harmony = (1..=6).map(|k| {
        if sum <= 1e-6 {
            return 0.0;
        }
        let (re, im) = tk.chroma.iter().enumerate().fold((0.0_f32, 0.0_f32), |(re, im), (n, c)| {
            let a = -2.0 * std::f32::consts::PI * (k * n) as f32 / 12.0;
            (re + c * a.cos(), im + c * a.sin())
        });
        (re * re + im * im).sqrt() / sum
    });
    let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
    mel.iter()
        .copied()
        .chain(spectral.iter().copied())
        .chain([felt_bpm, tk.stability])
        .chain(harmony)
        .chain([finite(lufs), finite(lra), dr.filter(|d| d.is_finite()).unwrap_or(0.0)])
        .collect()
}

/// Consecutive plays from history: `true` = both played through (they flowed), `false` = the second was
/// skipped right after a full play. Newest-first or any order is fine; entries are sorted by time.
pub fn orbit_pairs(history: &[PlayHistoryEntry]) -> Vec<(String, String, bool)> {
    let mut h: Vec<&PlayHistoryEntry> = history.iter().collect();
    h.sort_by_key(|e| e.played_at_unix);
    h.windows(2)
        .filter(|w| w[0].track_id != w[1].track_id && w[0].played_pct >= 80)
        // played_at is the last progress tick, so the gap is roughly the second track's listening time.
        .filter(|w| w[1].played_at_unix.saturating_sub(w[0].played_at_unix) as f64 <= w[1].duration.max(0.0) + 600.0)
        .filter_map(|w| match w[1].played_pct {
            80.. => Some((w[0].track_id.clone(), w[1].track_id.clone(), true)),
            0..30 => Some((w[0].track_id.clone(), w[1].track_id.clone(), false)),
            _ => None,
        })
        .collect()
}
