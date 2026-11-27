pub mod biquad;
pub mod convolution;
pub mod crossfeed;
pub mod dsd_pcm;
pub mod meter_tap;
pub mod resampler;

pub use biquad::{BiquadCoeffs, SlewedSection, magnitude_response_curve, parse_autoeq_parametric};
pub use convolution::PartitionedConvolver;
pub use crossfeed::{Bs2bCrossfeed, Bs2bPreset};
pub use dsd_pcm::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, DoPPacker, DsdToPcm64};
pub use meter_tap::{MeterTap, MeterWriter};
pub use resampler::SincResampler;

use arc_swap::ArcSwap;
use orbis_types::DspConfig;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

struct SharedParams {
    cfg: DspConfig,
    linear_volume: f64,
    loudness_gain_db: f64,
}

pub struct DspProcessor {
    sample_rate: f64,
    slew_alpha: f64,
    cur_gain: f64,
    target_gain: f64,
    loudness_gain_db: f64,
    sections: Vec<SlewedSection>,
    crossfeed_enabled: bool,
    bs2b: Bs2bCrossfeed,
    convolver: Option<PartitionedConvolver>,
    dither_24bit: bool,
    rng_state: u64,
    shared_params: Arc<ArcSwap<SharedParams>>,
    param_epoch: Arc<AtomicU64>,
    seen_epoch: u64,
    meter: MeterWriter,
    pub clipped_samples: u64,
    pub last_headroom_x: f32,
    pub peak_lr: [f32; 2],
}

impl DspProcessor {
    pub fn new(sample_rate: u32, cfg: &DspConfig, initial_volume: f64) -> Self {
        let sr = f64::from(sample_rate.max(8_000));
        // 10ms exponential slewing constant prevents zipper clicks during 120Hz UI edits.
        let slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let section_count = cfg.bands.len().max(8);
        let tap = Arc::new(MeterTap::new());
        let shared = Arc::new(ArcSwap::from_pointee(SharedParams {
            cfg: cfg.clone(),
            linear_volume: initial_volume,
            loudness_gain_db: 0.0,
        }));
        let mut proc = Self {
            sample_rate: sr,
            slew_alpha,
            cur_gain: 1.0,
            target_gain: 1.0,
            loudness_gain_db: 0.0,
            sections: vec![SlewedSection::default(); section_count],
            crossfeed_enabled: false,
            bs2b: Bs2bCrossfeed::new(sr, Bs2bPreset::Default),
            convolver: None,
            dither_24bit: false,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            shared_params: shared,
            param_epoch: Arc::new(AtomicU64::new(0)),
            seen_epoch: 0,
            meter: MeterWriter::new(tap),
            clipped_samples: 0,
            last_headroom_x: 120.0,
            peak_lr: [0.0; 2],
        };
        proc.update_config(cfg, initial_volume);
        proc.cur_gain = proc.target_gain;
        for sec in &mut proc.sections {
            sec.cur = sec.target;
        }
        proc
    }

    pub fn meter_tap(&self) -> Arc<MeterTap> {
        self.meter.tap()
    }

    /// Lock-free hot-swap handle safe to call from 120Hz UI / control threads.
    pub fn update_params_lockfree(&self, cfg: DspConfig, linear_volume: f64, loudness_gain_db: f64) {
        self.shared_params.store(Arc::new(SharedParams { cfg, linear_volume, loudness_gain_db }));
        self.param_epoch.fetch_add(1, Ordering::Release);
    }

    pub fn set_loudness_gain_db(&mut self, gain_db: f64) {
        let safe = if gain_db.is_finite() { gain_db.clamp(-24.0, 12.0) } else { 0.0 };
        self.loudness_gain_db = safe;
    }

    pub fn set_bs2b_preset(&mut self, preset: Bs2bPreset) {
        self.bs2b = Bs2bCrossfeed::new(self.sample_rate, preset);
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = f64::from(sample_rate.max(8_000));
        self.sample_rate = sr;
        self.slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        self.bs2b = Bs2bCrossfeed::new(sr, Bs2bPreset::Default);
    }

    pub fn load_impulse_response(&mut self, ir_l: &[f64], ir_r: &[f64]) {
        if let Some(ref mut conv) = self.convolver {
            conv.swap_ir(ir_l, ir_r);
        } else {
            self.convolver = Some(PartitionedConvolver::new(ir_l, ir_r, 256, self.sample_rate));
        }
    }

    pub fn clear_impulse_response(&mut self) {
        self.convolver = None;
    }

    pub fn reset_stream_state(&mut self) {
        for sec in &mut self.sections {
            sec.z1 = [0.0; 2];
            sec.z2 = [0.0; 2];
        }
        self.bs2b.reset();
        if let Some(ref mut conv) = self.convolver {
            conv.reset();
        }
        self.clipped_samples = 0;
        self.peak_lr = [0.0; 2];
        self.meter.tap().clear();
    }

    pub fn update_config(&mut self, cfg: &DspConfig, linear_volume: f64) {
        let preamp_db = if cfg.preamp_db.is_finite() { cfg.preamp_db } else { 0.0 };
        let vol = if linear_volume.is_finite() { linear_volume } else { 0.0 };
        let total_db = (preamp_db + self.loudness_gain_db).clamp(-36.0, 12.0);
        let preamp_lin = 10.0_f64.powf(total_db / 20.0);
        self.target_gain = (preamp_lin * vol.clamp(0.0, 1.0)).clamp(0.0, 4.0);
        self.crossfeed_enabled = cfg.crossfeed_enabled;
        self.dither_24bit = cfg.dither_24bit;
        if cfg.bands.len() > self.sections.len() {
            self.sections.resize(cfg.bands.len(), SlewedSection::default());
        }
        for (i, sec) in self.sections.iter_mut().enumerate() {
            sec.target = cfg
                .bands
                .get(i)
                .copied()
                .map(|b| BiquadCoeffs::peaking(b, self.sample_rate))
                .unwrap_or_default();
        }
    }

    fn poll_lockfree_params(&mut self) {
        let ep = self.param_epoch.load(Ordering::Acquire);
        if ep != self.seen_epoch {
            self.seen_epoch = ep;
            let snap = self.shared_params.load();
            self.loudness_gain_db = snap.loudness_gain_db.clamp(-24.0, 12.0);
            self.update_config(&snap.cfg, snap.linear_volume);
        }
    }

    #[inline]
    fn next_tpdf_24bit(&mut self) -> f64 {
        let mut step = || {
            self.rng_state ^= self.rng_state << 13;
            self.rng_state ^= self.rng_state >> 7;
            self.rng_state ^= self.rng_state << 17;
            (self.rng_state as f64 / u64::MAX as f64) - 0.5
        };
        (step() + step()) * (1.0 / 8_388_608.0)
    }

    fn is_unity_bypass(&self) -> bool {
        !self.crossfeed_enabled
            && !self.dither_24bit
            && self.convolver.is_none()
            && (self.cur_gain - 1.0).abs() < 1e-9
            && (self.target_gain - 1.0).abs() < 1e-9
            && self.sections.iter().all(SlewedSection::is_settled_identity)
    }

    #[inline]
    fn process_frame_f64(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        self.cur_gain += self.slew_alpha * (self.target_gain - self.cur_gain);
        x[0] = if x[0].is_finite() { x[0] * self.cur_gain } else { 0.0 };
        x[1] = if x[1].is_finite() { x[1] * self.cur_gain } else { 0.0 };

        for sec in &mut self.sections {
            if sec.is_settled_identity() {
                continue;
            }
            sec.cur.slew_towards(&sec.target, self.slew_alpha);
            for ch in 0..2 {
                let y = sec.cur.b0 * x[ch] + sec.z1[ch];
                let z1 = sec.cur.b1 * x[ch] - sec.cur.a1 * y + sec.z2[ch];
                let z2 = sec.cur.b2 * x[ch] - sec.cur.a2 * y;
                if y.is_finite() && z1.is_finite() && z2.is_finite() {
                    sec.z1[ch] = z1;
                    sec.z2[ch] = z2;
                    x[ch] = y;
                } else {
                    sec.z1[ch] = 0.0;
                    sec.z2[ch] = 0.0;
                    x[ch] = 0.0;
                }
            }
        }
        if let Some(ref mut conv) = self.convolver {
            x = conv.process_frame(x);
        }
        if self.crossfeed_enabled {
            x = self.bs2b.process_frame(x);
        }
        for ch in 0..2 {
            if self.dither_24bit {
                x[ch] += self.next_tpdf_24bit();
            }
            if !x[ch].is_finite() {
                x[ch] = 0.0;
            } else if x[ch].abs() > 1.0 {
                self.clipped_samples = self.clipped_samples.saturating_add(1);
                x[ch] = x[ch].clamp(-1.0, 1.0);
            }
        }
        x
    }

    pub fn process_f64(&mut self, interleaved: &mut [f64]) {
        self.poll_lockfree_params();
        if interleaved.len() < 2 { return; }
        let started = Instant::now();
        let mut peak = [0.0_f32; 2];
        for frame in interleaved.as_chunks_mut::<2>().0 {
            let y = if self.is_unity_bypass() { *frame } else { self.process_frame_f64(*frame) };
            *frame = y;
            peak[0] = peak[0].max(y[0].abs() as f32);
            peak[1] = peak[1].max(y[1].abs() as f32);
        }
        self.peak_lr = peak;
        let audio_secs = (interleaved.len() / 2) as f64 / self.sample_rate;
        self.last_headroom_x = (audio_secs / started.elapsed().as_secs_f64().max(1e-7)).clamp(1.0, 999.0) as f32;
    }

    pub fn process_stereo_f32(&mut self, interleaved: &mut [f32]) {
        self.poll_lockfree_params();
        if interleaved.len() < 2 { return; }
        let started = Instant::now();
        let mut peak = [0.0_f32; 2];
        if self.is_unity_bypass() {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                for (ch, slot) in frame.iter_mut().enumerate() {
                    let s = if slot.is_finite() { *slot } else { 0.0 };
                    *slot = if s.abs() > 1.0 {
                        self.clipped_samples = self.clipped_samples.saturating_add(1);
                        s.clamp(-1.0, 1.0)
                    } else { s };
                    peak[ch] = peak[ch].max(slot.abs());
                }
            }
        } else {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                let y = self.process_frame_f64([f64::from(frame[0]), f64::from(frame[1])]);
                frame[0] = y[0] as f32;
                frame[1] = y[1] as f32;
                peak[0] = peak[0].max(frame[0].abs());
                peak[1] = peak[1].max(frame[1].abs());
            }
        }
        self.peak_lr = peak;
        self.meter.ingest_stereo_f32(interleaved);
        let audio_secs = (interleaved.len() / 2) as f64 / self.sample_rate;
        self.last_headroom_x = (audio_secs / started.elapsed().as_secs_f64().max(1e-7)).clamp(1.0, 999.0) as f32;
    }
}
