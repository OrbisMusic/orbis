pub use crate::convolution_fft::{Complex64, fft_radix2};
use std::f64::consts::PI;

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
        for slot in &mut self.fdl {
            slot.fill(Complex64::default());
        }
        self.in_buf.fill(0.0);
        self.out_buf.fill(0.0);
        self.in_pos = 0;
        self.out_pos = 0;
        self.fdl_head = 0;
    }

    /// Takes over `old`'s input history (it does not depend on the IR) and computes the output the new IR gives for
    /// the block in progress, so a swapped IR sounds at once instead of after one silent block.
    fn adopt_history(&mut self, old: &Self) {
        self.in_buf.copy_from_slice(&old.in_buf);
        self.in_pos = old.in_pos;
        self.out_pos = old.out_pos;
        let (n_old, n_new) = (old.fdl.len(), self.fdl.len());
        // Age 0 is the spectrum written last, one slot before the head.
        for age in 0..n_old.min(n_new) {
            let (src, dst) = ((old.fdl_head + n_old - 1 - age) % n_old, (self.fdl_head + n_new - 1 - age) % n_new);
            self.fdl[dst].copy_from_slice(&old.fdl[src]);
        }
        self.acc_work.fill(Complex64::default());
        for p in 0..n_new {
            let (fdl_spec, ir_spec) = (&self.fdl[(self.fdl_head + n_new - 1 - p) % n_new], &self.ir_parts[p]);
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
        Self { block, sample_rate, active: [ChannelConvolver::new(ir_l, block), ChannelConvolver::new(ir_r, block)], fading_from: None, fade_pos: 0, fade_len }
    }

    /// Partition size, which is also the convolver's latency in frames.
    pub fn block(&self) -> usize {
        self.block
    }

    pub fn swap_ir(&mut self, ir_l: &[f64], ir_r: &[f64]) {
        let mut next = [ChannelConvolver::new(ir_l, self.block), ChannelConvolver::new(ir_r, self.block)];
        for (n, o) in next.iter_mut().zip(&self.active) {
            n.adopt_history(o);
        }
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
