use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, Default)]
pub struct Complex64 {
    pub re: f64,
    pub im: f64,
}

impl Complex64 {
    #[inline]
    pub fn new(re: f64, im: f64) -> Self { Self { re, im } }
}

impl std::ops::Mul for Complex64 {
    type Output = Self;
    #[inline]
    fn mul(self, o: Self) -> Self { Self { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re } }
}

impl std::ops::Add for Complex64 {
    type Output = Self;
    #[inline]
    fn add(self, o: Self) -> Self { Self { re: self.re + o.re, im: self.im + o.im } }
}

impl std::ops::Sub for Complex64 {
    type Output = Self;
    #[inline]
    fn sub(self, o: Self) -> Self { Self { re: self.re - o.re, im: self.im - o.im } }
}

/// In-place power-of-two FFT: uses Apple `Accelerate` `vDSP_fft_zipD` on macOS with radix-2 fallback.
pub fn fft_radix2(buf: &mut [Complex64], inverse: bool) {
    let n = buf.len();
    if n <= 1 || !n.is_power_of_two() {
        return;
    }
    if crate::vdsp_fft::vdsp_fft_inplace(buf, inverse) {
        return;
    }
    let mut j = 0_usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            buf.swap(i, j);
        }
    }
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut len = 2;
    while len <= n {
        let ang = sign * 2.0 * PI / (len as f64);
        let wlen = Complex64::new(ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let mut w = Complex64::new(1.0, 0.0);
            for k in 0..(len / 2) {
                let u = buf[i + k];
                let v = buf[i + k + len / 2] * w;
                buf[i + k] = u + v;
                buf[i + k + len / 2] = u - v;
                w = w * wlen;
            }
        }
        len <<= 1;
    }
    if inverse {
        let inv = 1.0 / (n as f64);
        for c in buf.iter_mut() {
            c.re *= inv;
            c.im *= inv;
        }
    }
}

#[derive(Clone)]
struct ChannelConvolver {
    block: usize,
    fft_size: usize,
    ir_parts: Vec<Vec<Complex64>>,
    fdl: Vec<Vec<Complex64>>,
    fdl_head: usize,
    in_buf: Vec<f64>,
    in_pos: usize,
    out_buf: Vec<f64>,
    out_pos: usize,
    fft_work: Vec<Complex64>,
    acc_work: Vec<Complex64>,
}

impl ChannelConvolver {
    fn new(ir: &[f64], block: usize) -> Self {
        let block = block.next_power_of_two().max(64);
        let fft_size = block * 2;
        let parts_count = ir.len().max(1).div_ceil(block);
        let mut ir_parts = Vec::with_capacity(parts_count);
        for p in 0..parts_count {
            let mut spec = vec![Complex64::default(); fft_size];
            let start = p * block;
            let end = (start + block).min(ir.len());
            for (i, &s) in ir[start..end].iter().enumerate() {
                spec[i].re = s;
            }
            if ir.is_empty() && p == 0 {
                spec[0].re = 1.0;
            }
            fft_radix2(&mut spec, false);
            ir_parts.push(spec);
        }
        Self {
            block,
            fft_size,
            fdl: vec![vec![Complex64::default(); fft_size]; parts_count],
            fdl_head: 0,
            in_buf: vec![0.0; fft_size],
            in_pos: 0,
            out_buf: vec![0.0; block],
            out_pos: 0,
            fft_work: vec![Complex64::default(); fft_size],
            acc_work: vec![Complex64::default(); fft_size],
            ir_parts,
        }
    }

    fn reset(&mut self) {
        for slot in &mut self.fdl { slot.fill(Complex64::default()); }
        self.in_buf.fill(0.0);
        self.out_buf.fill(0.0);
        self.in_pos = 0;
        self.out_pos = 0;
        self.fdl_head = 0;
    }

    fn process_sample(&mut self, x: f64) -> f64 {
        let y = self.out_buf[self.out_pos];
        self.in_buf[self.block + self.in_pos] = x;
        self.in_pos += 1;
        self.out_pos += 1;
        if self.in_pos >= self.block {
            self.convolve_block();
            self.in_buf.copy_within(self.block..self.fft_size, 0);
            self.in_pos = 0;
            self.out_pos = 0;
        }
        y
    }

    fn convolve_block(&mut self) {
        for i in 0..self.fft_size {
            self.fft_work[i] = Complex64::new(self.in_buf[i], 0.0);
        }
        fft_radix2(&mut self.fft_work, false);
        self.fdl[self.fdl_head].copy_from_slice(&self.fft_work);
        self.acc_work.fill(Complex64::default());
        let n_parts = self.ir_parts.len();
        for p in 0..n_parts {
            let fdl_idx = (self.fdl_head + n_parts - p) % n_parts;
            let fdl_spec = &self.fdl[fdl_idx];
            let ir_spec = &self.ir_parts[p];
            for k in 0..self.fft_size {
                let prod = fdl_spec[k] * ir_spec[k];
                self.acc_work[k].re += prod.re;
                self.acc_work[k].im += prod.im;
            }
        }
        fft_radix2(&mut self.acc_work, true);
        for i in 0..self.block {
            self.out_buf[i] = self.acc_work[self.block + i].re;
        }
        self.fdl_head = (self.fdl_head + 1) % n_parts;
    }
}

/// Uniform Partitioned Overlap-Save True-Stereo Convolution with `20ms` equal-power IR crossfade.
pub struct PartitionedConvolver {
    block: usize,
    sample_rate: f64,
    active: [ChannelConvolver; 2],
    fading_from: Option<[ChannelConvolver; 2]>,
    fade_pos: usize,
    fade_len: usize,
}

impl PartitionedConvolver {
    pub fn new(ir_l: &[f64], ir_r: &[f64], block: usize, sample_rate: f64) -> Self {
        let fade_len = ((sample_rate.max(8_000.0) * 0.020).round() as usize).max(16);
        Self {
            block,
            sample_rate,
            active: [ChannelConvolver::new(ir_l, block), ChannelConvolver::new(ir_r, block)],
            fading_from: None,
            fade_pos: 0,
            fade_len,
        }
    }

    /// Partition size, which is also the convolver's latency in frames.
    pub fn block(&self) -> usize { self.block }

    pub fn swap_ir(&mut self, ir_l: &[f64], ir_r: &[f64]) {
        let next = [ChannelConvolver::new(ir_l, self.block), ChannelConvolver::new(ir_r, self.block)];
        let prev = std::mem::replace(&mut self.active, next);
        self.fading_from = Some(prev);
        self.fade_pos = 0;
        self.fade_len = ((self.sample_rate.max(8_000.0) * 0.020).round() as usize).max(16);
    }

    pub fn reset(&mut self) {
        self.active[0].reset();
        self.active[1].reset();
        self.fading_from = None;
        self.fade_pos = 0;
    }

    #[inline]
    pub fn process_frame(&mut self, x: [f64; 2]) -> [f64; 2] {
        let new_out = [self.active[0].process_sample(x[0]), self.active[1].process_sample(x[1])];
        if let Some(ref mut old) = self.fading_from {
            let old_out = [old[0].process_sample(x[0]), old[1].process_sample(x[1])];
            let t = (self.fade_pos as f64 / self.fade_len as f64).clamp(0.0, 1.0);
            let a = (t * PI * 0.5).cos();
            let b = (t * PI * 0.5).sin();
            self.fade_pos += 1;
            if self.fade_pos >= self.fade_len {
                self.fading_from = None;
            }
            [old_out[0] * a + new_out[0] * b, old_out[1] * a + new_out[1] * b]
        } else {
            new_out
        }
    }
}
