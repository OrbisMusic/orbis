// gemv_cosine calls Accelerate's cblas_sgemv (an Apple API).
#![allow(unsafe_code)]
use crate::tempo_key::TempoKey;
use orbis_types::{CurationState, PlayHistoryEntry};
use std::collections::HashMap;

/// Raw per-track feature vector, standardized per library at index time. Groups (start..end):
/// timbre = 64 Log-Mel mean/std (L2-normalized), spectral = centroid/rolloff/flatness/ZCR mean+std,
/// rhythm = felt BPM (80–160, 0 = unknown) + beat-grid stability, harmony = |DFT k=1..6| of chroma
/// (key-invariant: a song and its transposition match), dynamics = LUFS, LRA, DR (0 = unknown).
pub const EMBEDDING_DIM: usize = 83;
const LEGACY_DIM: usize = 64;
const GROUPS: [(usize, usize); 5] = [(0, 64), (64, 72), (72, 74), (74, 80), (80, 83)];
/// Raw zero means "not measured" for these dims (tempo, beat stability, DR), so they never pull tracks together.
const MISSING_IF_ZERO: [usize; 3] = [72, 73, 82];
const HARMONY: (usize, usize) = GROUPS[3];
/// Prior group weights (timbre, spectral, rhythm, harmony, dynamics); listening history adjusts them.
pub const DEFAULT_WEIGHTS: [f32; 5] = [0.35, 0.20, 0.15, 0.15, 0.15];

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

/// Contiguous L2-normalized embedding matrix for `< 0.5ms` Orbit Radio similarity via Apple `Accelerate` `cblas_sgemv`.
pub struct OrbitIndex {
    track_ids: Vec<String>,
    index_by_id: HashMap<String, usize>,
    matrix: Vec<f32>,
    weights: [f32; 5],
}

impl Default for OrbitIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl OrbitIndex {
    pub fn new() -> Self {
        Self { track_ids: Vec::new(), index_by_id: HashMap::new(), matrix: Vec::new(), weights: DEFAULT_WEIGHTS }
    }

    /// Builds an index from `(track_id, curation, is_online, features)` with the prior weights,
    /// hard-excluding `Hidden` and offline tracks.
    pub fn build(rows: Vec<(String, CurationState, bool, Vec<f32>)>) -> Self {
        Self::build_personalized(rows, &[])
    }

    /// Like `build`, with group weights tuned to `pairs` from `orbit_pairs` (prior weights when history is thin).
    pub fn build_personalized(rows: Vec<(String, CurationState, bool, Vec<f32>)>, pairs: &[(String, String, bool)]) -> Self {
        let mut idx = Self::new();
        let mut present: Vec<bool> = Vec::new();
        for (id, curation, online, mut v) in rows {
            if !online || curation == CurationState::Hidden || !v.iter().all(|x| x.is_finite()) {
                continue;
            }
            // Pre-v2 rows only carry timbre until re-analysed; their other groups count as unknown.
            let legacy = v.len() == LEGACY_DIM;
            if !legacy && v.len() != EMBEDDING_DIM {
                continue;
            }
            v.resize(EMBEDDING_DIM, 0.0);
            if v[..LEGACY_DIM].iter().map(|x| x * x).sum::<f32>() < 1e-12 {
                continue;
            }
            let harmony_known = v[HARMONY.0..HARMONY.1].iter().any(|x| *x != 0.0);
            present.extend((0..EMBEDDING_DIM).map(|d| {
                d < LEGACY_DIM || (!legacy && !(MISSING_IF_ZERO.contains(&d) && v[d] == 0.0) && (harmony_known || !(HARMONY.0..HARMONY.1).contains(&d)))
            }));
            if v[72] > 0.0 {
                v[72] = (v[72] / 120.0).log2();
            }
            idx.index_by_id.insert(id.clone(), idx.track_ids.len());
            idx.track_ids.push(id);
            idx.matrix.extend(v);
        }
        let n = idx.track_ids.len();
        // Z-score every dim over the library so no unit (kHz vs LUFS) or shared spectral tilt dominates.
        for d in 0..EMBEDDING_DIM {
            let (mut cnt, mut mean, mut m2) = (0.0_f64, 0.0_f64, 0.0_f64);
            for r in (0..n).filter(|r| present[r * EMBEDDING_DIM + d]) {
                let x = f64::from(idx.matrix[r * EMBEDDING_DIM + d]);
                cnt += 1.0;
                let delta = x - mean;
                mean += delta / cnt;
                m2 += delta * (x - mean);
            }
            let sd = if cnt > 1.0 { (m2 / cnt).sqrt() } else { 0.0 };
            for r in 0..n {
                let i = r * EMBEDDING_DIM + d;
                idx.matrix[i] = if present[i] && sd > 1e-9 { ((f64::from(idx.matrix[i]) - mean) / sd) as f32 } else { 0.0 };
            }
        }
        // Unit-normalize each group so its share of the cosine is its weight, not its dimension count.
        for row in idx.matrix.chunks_exact_mut(EMBEDDING_DIM) {
            for &(a, b) in &GROUPS {
                let norm = row[a..b].iter().map(|x| x * x).sum::<f32>().sqrt();
                row[a..b].iter_mut().for_each(|x| *x = if norm > 1e-6 { *x / norm } else { 0.0 });
            }
        }
        idx.weights = idx.learn_weights(pairs);
        for row in idx.matrix.chunks_exact_mut(EMBEDDING_DIM) {
            for (g, &(a, b)) in GROUPS.iter().enumerate() {
                let w = idx.weights[g].sqrt();
                row[a..b].iter_mut().for_each(|x| *x *= w);
            }
            let norm = row.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
            row.iter_mut().for_each(|x| *x /= norm);
        }
        idx
    }

    /// Per group: how much better it separates "flowed" pairs from "skipped" pairs (standardized mean gap),
    /// turned into a bounded multiplier (0.5x..2x) on the prior. Needs 20 flowed + 10 skipped pairs.
    fn learn_weights(&self, pairs: &[(String, String, bool)]) -> [f32; 5] {
        let mut sims: [[Vec<f32>; 2]; 5] = Default::default();
        for (a, b, flowed) in pairs {
            let (Some(&ra), Some(&rb)) = (self.index_by_id.get(a), self.index_by_id.get(b)) else { continue };
            let (va, vb) = (&self.matrix[ra * EMBEDDING_DIM..][..EMBEDDING_DIM], &self.matrix[rb * EMBEDDING_DIM..][..EMBEDDING_DIM]);
            for (g, &(s, e)) in GROUPS.iter().enumerate() {
                sims[g][usize::from(*flowed)].push(va[s..e].iter().zip(&vb[s..e]).map(|(x, y)| x * y).sum());
            }
        }
        if sims[0][1].len() < 20 || sims[0][0].len() < 10 {
            return DEFAULT_WEIGHTS;
        }
        let stats = |v: &[f32]| {
            let m = v.iter().sum::<f32>() / v.len() as f32;
            (m, v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32)
        };
        let mut w = DEFAULT_WEIGHTS;
        for (g, wg) in w.iter_mut().enumerate() {
            let ((mp, vp), (mn, vn)) = (stats(&sims[g][1]), stats(&sims[g][0]));
            let gap = (mp - mn) / ((vp + vn) / 2.0 + 1e-3).sqrt();
            *wg *= gap.exp().clamp(0.5, 2.0);
        }
        let total: f32 = w.iter().sum();
        w.map(|x| x / total)
    }

    /// Group weights in use (timbre, spectral, rhythm, harmony, dynamics).
    pub fn weights(&self) -> [f32; 5] {
        self.weights
    }

    pub fn len(&self) -> usize {
        self.track_ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.track_ids.is_empty()
    }

    /// Returns up to `limit` acoustically nearest tracks (excluding `seed_id`).
    pub fn nearest(&self, seed_id: &str, limit: usize) -> Vec<(String, f32)> {
        let Some(&seed_row) = self.index_by_id.get(seed_id) else {
            return Vec::new();
        };
        let n = self.track_ids.len();
        if n <= 1 || limit == 0 {
            return Vec::new();
        }
        let seed_vec = &self.matrix[seed_row * EMBEDDING_DIM..(seed_row + 1) * EMBEDDING_DIM];
        let mut scores = vec![0.0_f32; n];
        gemv_cosine(&self.matrix, n, EMBEDDING_DIM, seed_vec, &mut scores);

        let mut ranked: Vec<(usize, f32)> = scores.into_iter().enumerate().filter(|&(i, s)| i != seed_row && s.is_finite()).collect();
        if ranked.is_empty() {
            return Vec::new();
        }
        let take = limit.min(ranked.len());
        ranked.select_nth_unstable_by(take - 1, |a, b| b.1.total_cmp(&a.1));
        ranked.truncate(take);
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked.into_iter().map(|(i, s)| (self.track_ids[i].clone(), s)).collect()
    }
}

#[cfg(target_os = "macos")]
fn gemv_cosine(matrix: &[f32], rows: usize, cols: usize, x: &[f32], y: &mut [f32]) {
    const CBLAS_ROW_MAJOR: i32 = 101;
    const CBLAS_NO_TRANS: i32 = 111;
    // SAFETY: the signature matches cblas_sgemv in Accelerate/vecLib/cblas.h.
    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn cblas_sgemv(
            order: i32,
            trans: i32,
            m: i32,
            n: i32,
            alpha: f32,
            a: *const f32,
            lda: i32,
            x: *const f32,
            incx: i32,
            beta: f32,
            y: *mut f32,
            incy: i32,
        );
    }
    // SAFETY: matrix holds rows * cols floats, x at least cols and y at least rows (nearest passes the
    // index matrix, one of its rows and an n-long score vector); BLAS reads matrix and x and writes only y.
    unsafe {
        cblas_sgemv(CBLAS_ROW_MAJOR, CBLAS_NO_TRANS, rows as i32, cols as i32, 1.0, matrix.as_ptr(), cols as i32, x.as_ptr(), 1, 0.0, y.as_mut_ptr(), 1);
    }
}

#[cfg(not(target_os = "macos"))]
fn gemv_cosine(matrix: &[f32], rows: usize, cols: usize, x: &[f32], y: &mut [f32]) {
    for r in 0..rows {
        let row = &matrix[r * cols..(r + 1) * cols];
        y[r] = row.iter().zip(x.iter()).map(|(a, b)| a * b).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tk(bpm: f32, chroma: [f32; 12]) -> TempoKey {
        TempoKey { bpm: Some(bpm), key: None, stability: 0.5, chroma }
    }

    #[test]
    fn harmony_is_transposition_invariant_and_tempo_octave_folded() {
        let c_major = [1.0, 0.0, 0.5, 0.0, 0.8, 0.6, 0.0, 0.9, 0.0, 0.5, 0.0, 0.3];
        let mut d_major = c_major;
        d_major.rotate_right(2);
        let (mel, sp) = (vec![0.1; 64], [1.0; 8]);
        let a = embed(&mel, &sp, &tk(60.0, c_major), -14.0, 6.0, Some(10.0));
        let b = embed(&mel, &sp, &tk(120.0, d_major), -14.0, 6.0, None);
        assert_eq!(a.len(), EMBEDDING_DIM);
        for d in HARMONY.0..HARMONY.1 {
            assert!((a[d] - b[d]).abs() < 1e-5, "dim {d}: {} vs {}", a[d], b[d]);
        }
        assert_eq!((a[72], b[72]), (120.0, 120.0), "60 BPM folds to 120");
        assert_eq!(b[82], 0.0, "unknown DR stays 0 (= missing)");
    }

    #[test]
    fn learns_to_trust_the_group_that_predicts_skips() {
        // Timbre is random noise; rhythm (tempo) alone decides whether the next track was kept or skipped.
        let mut rows = Vec::new();
        let mut seed = 7_u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / 16_777_216.0
        };
        for i in 0..60 {
            let bpm = if i % 2 == 0 { 90.0 } else { 150.0 };
            let mel: Vec<f32> = (0..64).map(|_| rnd()).collect();
            let sp: [f32; 8] = std::array::from_fn(|_| rnd());
            let mut chroma = [0.0; 12];
            chroma.iter_mut().for_each(|c| *c = rnd());
            rows.push((format!("t{i}"), CurationState::Standard, true, embed(&mel, &sp, &tk(bpm, chroma), -14.0 + rnd(), 5.0 + rnd(), Some(8.0 + rnd()))));
        }
        let mut pairs = Vec::new();
        for i in 0..58 {
            pairs.push((format!("t{i}"), format!("t{}", i + 2), true)); // same tempo -> kept
            pairs.push((format!("t{i}"), format!("t{}", i + 1), false)); // other tempo -> skipped
        }
        let w = OrbitIndex::build_personalized(rows.clone(), &pairs).weights();
        assert!(w[2] > DEFAULT_WEIGHTS[2] * 1.5, "rhythm weight should grow: {w:?}");
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert_eq!(OrbitIndex::build_personalized(rows, &pairs[..10]).weights(), DEFAULT_WEIGHTS, "thin history keeps the prior");
    }

    #[test]
    fn pairs_from_history_mark_flow_and_skips() {
        let e = |id: u64, t: &str, at: u64, pct: u8| PlayHistoryEntry { id, track_id: t.into(), played_at_unix: at, played_pct: pct, duration: 200.0 };
        // Newest first, like the UI stores it.
        let h = vec![e(4, "d", 5_000, 100), e(3, "c", 420, 10), e(2, "b", 400, 95), e(1, "a", 200, 100)];
        assert_eq!(orbit_pairs(&h), vec![("a".into(), "b".into(), true), ("b".into(), "c".into(), false)], "d is hours later: no pair");
    }
}
