use crate::convolution::Complex64;

/// Runs an in-place power-of-two double-precision FFT using Apple `Accelerate` (`vDSP_fft_zipD`).
/// Returns `true` if handled via Accelerate, `false` to fall back to portable Rust radix-2.
#[cfg(target_os = "macos")]
pub fn vdsp_fft_inplace(buf: &mut [Complex64], inverse: bool) -> bool {
    use std::ffi::c_void;

    let n = buf.len();
    if n < 8 || !n.is_power_of_two() {
        return false;
    }
    let log2n = n.trailing_zeros() as usize;

    #[repr(C)]
    struct DspDoubleSplitComplex {
        realp: *mut f64,
        imagp: *mut f64,
    }

    const K_FFT_RADIX2: i32 = 0;
    const K_FFT_DIRECTION_FORWARD: i32 = 1;
    const K_FFT_DIRECTION_INVERSE: i32 = -1;

    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vDSP_create_fftsetupD(log2n: usize, radix: i32) -> *mut c_void;
        fn vDSP_fft_zipD(
            setup: *mut c_void,
            c: *const DspDoubleSplitComplex,
            ic: isize,
            log2n: usize,
            direction: i32,
        );
        fn vDSP_destroy_fftsetupD(setup: *mut c_void);
    }

    let mut real = vec![0.0_f64; n];
    let mut imag = vec![0.0_f64; n];
    for (i, c) in buf.iter().enumerate() {
        real[i] = c.re;
        imag[i] = c.im;
    }

    unsafe {
        let setup = vDSP_create_fftsetupD(log2n, K_FFT_RADIX2);
        if setup.is_null() {
            return false;
        }
        let split = DspDoubleSplitComplex { realp: real.as_mut_ptr(), imagp: imag.as_mut_ptr() };
        let dir = if inverse { K_FFT_DIRECTION_INVERSE } else { K_FFT_DIRECTION_FORWARD };
        vDSP_fft_zipD(setup, &split, 1, log2n, dir);
        vDSP_destroy_fftsetupD(setup);
    }

    let scale = if inverse { 1.0 / (n as f64) } else { 1.0 };
    for (i, c) in buf.iter_mut().enumerate() {
        c.re = real[i] * scale;
        c.im = imag[i] * scale;
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn vdsp_fft_inplace(_buf: &mut [Complex64], _inverse: bool) -> bool {
    false
}
