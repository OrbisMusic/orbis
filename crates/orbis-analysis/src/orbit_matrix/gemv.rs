// gemv_cosine calls Accelerate's cblas_sgemv (an Apple API).
#![allow(unsafe_code)]

#[cfg(target_os = "macos")]
pub(super) fn gemv_cosine(matrix: &[f32], rows: usize, cols: usize, x: &[f32], y: &mut [f32]) {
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
pub(super) fn gemv_cosine(matrix: &[f32], rows: usize, cols: usize, x: &[f32], y: &mut [f32]) {
    for r in 0..rows {
        let row = &matrix[r * cols..(r + 1) * cols];
        y[r] = row.iter().zip(x.iter()).map(|(a, b)| a * b).sum();
    }
}
