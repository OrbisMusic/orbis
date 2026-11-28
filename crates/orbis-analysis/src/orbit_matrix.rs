use orbis_types::CurationState;
use std::collections::HashMap;

pub const EMBEDDING_DIM: usize = 64;

/// Contiguous L2-normalized embedding matrix for `< 0.5ms` Orbit Radio similarity via Apple `Accelerate` `cblas_sgemv`.
pub struct OrbitIndex {
    track_ids: Vec<String>,
    index_by_id: HashMap<String, usize>,
    matrix: Vec<f32>,
}

impl Default for OrbitIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl OrbitIndex {
    pub fn new() -> Self {
        Self {
            track_ids: Vec::new(),
            index_by_id: HashMap::new(),
            matrix: Vec::new(),
        }
    }

    /// Builds an index from `(track_id, curation, is_online, mel_64)`, hard-excluding `Hidden` and offline tracks.
    pub fn build(rows: Vec<(String, CurationState, bool, Vec<f32>)>) -> Self {
        let mut idx = Self::new();
        for (id, curation, online, vec64) in rows {
            if !online
                || curation == CurationState::Hidden
                || vec64.len() != EMBEDDING_DIM
                || !vec64.iter().all(|v| v.is_finite())
            {
                continue;
            }
            let norm: f32 = vec64.iter().map(|v| v * v).sum::<f32>().sqrt();
            if !norm.is_finite() || norm < 1e-6 {
                continue;
            }
            let row_idx = idx.track_ids.len();
            idx.index_by_id.insert(id.clone(), row_idx);
            idx.track_ids.push(id);
            idx.matrix.extend(vec64.into_iter().map(|v| v / norm));
        }
        idx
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

        let mut ranked: Vec<(usize, f32)> = scores
            .into_iter()
            .enumerate()
            .filter(|&(i, s)| i != seed_row && s.is_finite())
            .collect();
        if ranked.is_empty() {
            return Vec::new();
        }
        let take = limit.min(ranked.len());
        ranked.select_nth_unstable_by(take - 1, |a, b| b.1.total_cmp(&a.1));
        ranked.truncate(take);
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked
            .into_iter()
            .map(|(i, s)| (self.track_ids[i].clone(), s))
            .collect()
    }
}

#[cfg(target_os = "macos")]
fn gemv_cosine(matrix: &[f32], rows: usize, cols: usize, x: &[f32], y: &mut [f32]) {
    const CBLAS_ROW_MAJOR: i32 = 101;
    const CBLAS_NO_TRANS: i32 = 111;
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
    unsafe {
        cblas_sgemv(
            CBLAS_ROW_MAJOR,
            CBLAS_NO_TRANS,
            rows as i32,
            cols as i32,
            1.0,
            matrix.as_ptr(),
            cols as i32,
            x.as_ptr(),
            1,
            0.0,
            y.as_mut_ptr(),
            1,
        );
    }
}

#[cfg(not(target_os = "macos"))]
fn gemv_cosine(matrix: &[f32], rows: usize, cols: usize, x: &[f32], y: &mut [f32]) {
    for r in 0..rows {
        let row = &matrix[r * cols..(r + 1) * cols];
        y[r] = row.iter().zip(x.iter()).map(|(a, b)| a * b).sum();
    }
}
