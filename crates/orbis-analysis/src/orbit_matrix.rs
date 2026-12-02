mod embed;
mod gemv;

pub use embed::{embed, orbit_pairs};

use gemv::gemv_cosine;
use orbis_types::CurationState;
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
        for row in idx.matrix.as_chunks_mut::<EMBEDDING_DIM>().0 {
            for &(a, b) in &GROUPS {
                let norm = row[a..b].iter().map(|x| x * x).sum::<f32>().sqrt();
                row[a..b].iter_mut().for_each(|x| *x = if norm > 1e-6 { *x / norm } else { 0.0 });
            }
        }
        idx.weights = idx.learn_weights(pairs);
        for row in idx.matrix.as_chunks_mut::<EMBEDDING_DIM>().0 {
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
