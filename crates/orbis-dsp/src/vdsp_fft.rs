// Calls Apple Accelerate (vDSP) through FFI.
#![allow(unsafe_code)]

use crate::convolution::Complex64;

/// Runs an in-place power-of-two double-precision FFT using Apple `Accelerate` (`vDSP_fft_zipD`).
/// Caches `FFTSetupD` once per process and reuses thread-local scratch buffers (zero RT alloc churn).
#[cfg(target_os = "macos")]
pub fn vdsp_fft_inplace(buf: &mut [Complex64], inverse: bool) -> bool {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    const MAX_LOG2N: usize = 16;
    const K_FFT_RADIX2: i32 = 0;
    const K_FFT_DIRECTION_FORWARD: i32 = 1;
    const K_FFT_DIRECTION_INVERSE: i32 = -1;

    let n = buf.len();
    if n < 8 || !n.is_power_of_two() {
        return false;
    }
    let log2n = n.trailing_zeros() as usize;
    if log2n > MAX_LOG2N {
        return false;
    }

    #[repr(C)]
    struct DspDoubleSplitComplex {
        realp: *mut f64,
        imagp: *mut f64,
    }

    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vDSP_create_fftsetupD(log2n: usize, radix: i32) -> *mut c_void;
        fn vDSP_fft_zipD(setup: *mut c_void, c: *const DspDoubleSplitComplex, ic: isize, log2n: usize, direction: i32);
    }

    static FFT_SETUP: OnceLock<usize> = OnceLock::new();
    // SAFETY: `vDSP_create_fftsetupD` takes plain integers and returns an owned setup (or null, checked below);
    // it is created once per process and never destroyed, so the address stays valid for every later call.
    let setup_addr = *FFT_SETUP.get_or_init(|| unsafe { vDSP_create_fftsetupD(MAX_LOG2N, K_FFT_RADIX2) as usize });
    if setup_addr == 0 {
        return false;
    }

    thread_local! {
        static SCRATCH: RefCell<(Vec<f64>, Vec<f64>)> = const { RefCell::new((Vec::new(), Vec::new())) };
    }

    SCRATCH.with(|cell| {
        let mut guard = cell.borrow_mut();
        let (real, imag) = &mut *guard;
        if real.len() < n {
            real.resize(n, 0.0);
            imag.resize(n, 0.0);
        }
        for (i, c) in buf.iter().enumerate() {
            real[i] = c.re;
            imag[i] = c.im;
        }
        // SAFETY: `FFT_SETUP` is initialized once for `MAX_LOG2N >= log2n` and read-only across calls;
        // `real` and `imag` have at least `n = 1 << log2n` elements.
        unsafe {
            let split = DspDoubleSplitComplex { realp: real.as_mut_ptr(), imagp: imag.as_mut_ptr() };
            let dir = if inverse { K_FFT_DIRECTION_INVERSE } else { K_FFT_DIRECTION_FORWARD };
            vDSP_fft_zipD(setup_addr as *mut c_void, &split, 1, log2n, dir);
        }
        let scale = if inverse { 1.0 / (n as f64) } else { 1.0 };
        for (i, c) in buf.iter_mut().enumerate() {
            c.re = real[i] * scale;
            c.im = imag[i] * scale;
        }
    });
    true
}

#[cfg(not(target_os = "macos"))]
pub fn vdsp_fft_inplace(_buf: &mut [Complex64], _inverse: bool) -> bool {
    false
}
