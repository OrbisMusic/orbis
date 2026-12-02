pub mod biquad;
pub mod convolution;
pub mod dither;
pub mod dsd_pcm;
pub mod headphone_catalog;
pub mod headspace;
pub mod meter_tap;
pub mod resampler;
pub mod sdm;
pub mod speaker;
mod vdsp_fft;

pub use biquad::{BiquadCoeffs, SlewedSection, magnitude_response_curve, parse_autoeq_parametric};
pub use convolution::PartitionedConvolver;
pub use dither::Requantizer;
pub use dsd_pcm::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, DoPPacker, DsdToPcm64};
pub use headphone_catalog::{HeadphoneForm, HeadphonePreset, builtin_headphone_catalog};
pub use headspace::{HeadModel, HeadSpace};
pub use meter_tap::{MeterTap, MeterWriter};
pub use resampler::SincResampler;
pub use sdm::StereoSdm;
pub use speaker::SpeakerSetupProcessor;

use orbis_types::{DspConfig, MAX_PEQ_BANDS};
use std::sync::Arc;
use std::time::Instant;

pub struct DspProcessor {
    sample_rate: f64,
    slew_alpha: f64,
    cur_gain: f64,
    target_gain: f64,
    loudness_gain_db: f64,
    sections: Vec<SlewedSection>,
    last_bands: Vec<orbis_types::PeqBand>,
    crossfeed_enabled: bool,
    headspace: HeadSpace,
    headspace_cfg: orbis_types::HeadSpaceConfig,
    speaker: SpeakerSetupProcessor,
    convolver: Option<PartitionedConvolver>,
    dither_24bit: bool,
    dither: Requantizer,
    dither_cfg: orbis_types::DitherConfig,
    meter: MeterWriter,
    pub clipped_samples: u64,
    pub last_headroom_x: f32,
    pub peak_lr: [f32; 2],
}

impl DspProcessor {
    pub fn new(sample_rate: u32, cfg: &DspConfig, initial_volume: f64) -> Self {
        let sr = f64::from(sample_rate.max(8_000));
        let slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let tap = Arc::new(MeterTap::new());
        let init_bands: Vec<_> = cfg.bands.iter().take(MAX_PEQ_BANDS).copied().map(orbis_types::PeqBand::clamped).collect();
        let mut proc = Self {
            sample_rate: sr,
            slew_alpha,
            cur_gain: 1.0,
            target_gain: 1.0,
            loudness_gain_db: 0.0,
            sections: vec![SlewedSection::default(); init_bands.len().clamp(8, MAX_PEQ_BANDS)],
            last_bands: init_bands,
            crossfeed_enabled: false,
            headspace: HeadSpace::new(sr, &cfg.headspace),
            headspace_cfg: cfg.headspace,
            speaker: SpeakerSetupProcessor::new(sample_rate, cfg.speaker),
            convolver: None,
            dither_24bit: false,
            dither: Requantizer::new(cfg.dither, sr),
            dither_cfg: cfg.dither,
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

    /// Noise shaper actually running (Psychoacoustic falls back to Light above 50 kHz).
    pub fn effective_noise_shaping(&self) -> orbis_types::NoiseShaping {
        self.dither.effective_shaping()
    }

    pub fn meter_tap(&self) -> Arc<MeterTap> {
        self.meter.tap()
    }

    pub fn set_loudness_gain_db(&mut self, gain_db: f64) {
        self.loudness_gain_db = if gain_db.is_finite() { gain_db.clamp(-24.0, 12.0) } else { 0.0 };
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = f64::from(sample_rate.max(8_000));
        self.sample_rate = sr;
        self.slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        self.headspace = HeadSpace::new(sr, &self.headspace_cfg);
        self.dither = Requantizer::new(self.dither_cfg, sr);
        self.speaker.set_sample_rate(sample_rate);
        for (i, sec) in self.sections.iter_mut().enumerate() {
            sec.set_target(self.last_bands.get(i).copied().map(|b| BiquadCoeffs::from_band(b, sr)).unwrap_or_default());
            sec.cur = sec.target;
        }
    }

    pub fn load_impulse_response(&mut self, ir_l: &[f64], ir_r: &[f64]) {
        // Bigger partitions for long IRs: 131072 taps at block 256 would be 512 partitions per block.
        let block = (ir_l.len().max(ir_r.len()) / 32).next_power_of_two().clamp(256, 4096);
        match self.convolver {
            Some(ref mut conv) if conv.block() == block => conv.swap_ir(ir_l, ir_r),
            _ => self.convolver = Some(PartitionedConvolver::new(ir_l, ir_r, block, self.sample_rate)),
        }
    }
    pub fn clear_impulse_response(&mut self) {
        self.convolver = None;
    }
    pub fn has_impulse_response(&self) -> bool {
        self.convolver.is_some()
    }

    pub fn reset_stream_state(&mut self) {
        for sec in &mut self.sections {
            sec.z1 = [0.0; 2];
            sec.z2 = [0.0; 2];
        }
        self.headspace.reset();
        self.dither.reset();
        self.speaker.reset();
        if let Some(ref mut conv) = self.convolver {
            conv.reset();
        }
        self.clipped_samples = 0;
        self.peak_lr = [0.0; 2];
        self.meter.tap().clear();
    }

    pub fn update_config(&mut self, cfg: &DspConfig, linear_volume: f64) {
        let preamp_db = if cfg.preamp_db.is_finite() { cfg.preamp_db.clamp(-24.0, 12.0) } else { 0.0 };
        let vol = if linear_volume.is_finite() { linear_volume } else { 0.0 };
        let total_db = (preamp_db + self.loudness_gain_db).clamp(-36.0, 12.0);
        self.target_gain = (10.0_f64.powf(total_db / 20.0) * vol.clamp(0.0, 1.0)).clamp(0.0, 4.0);
        if !self.cur_gain.is_finite() {
            self.cur_gain = self.target_gain;
        }
        self.crossfeed_enabled = cfg.crossfeed_enabled;
        self.dither_24bit = cfg.dither_24bit;
        if cfg.headspace != self.headspace_cfg {
            self.headspace_cfg = cfg.headspace;
            self.headspace.update(&cfg.headspace);
        }
        if cfg.dither != self.dither_cfg {
            self.dither_cfg = cfg.dither;
            self.dither = Requantizer::new(cfg.dither, self.sample_rate);
        }
        self.speaker.update(cfg.speaker);
        let capped: Vec<_> = cfg.bands.iter().take(MAX_PEQ_BANDS).copied().map(orbis_types::PeqBand::clamped).collect();
        if capped.len() > self.sections.len() {
            self.sections.resize(capped.len().min(MAX_PEQ_BANDS), SlewedSection::default());
        } else if self.sections.len() > MAX_PEQ_BANDS {
            self.sections.truncate(MAX_PEQ_BANDS);
        }
        for (i, sec) in self.sections.iter_mut().enumerate() {
            sec.set_target(capped.get(i).copied().map(|b| BiquadCoeffs::from_band(b, self.sample_rate)).unwrap_or_default());
        }
        self.last_bands = capped;
    }

    fn is_unity_bypass(&self) -> bool {
        !self.dither_24bit && self.is_core_identity()
    }

    /// Every stage before the clip guard / dither is a settled no-op.
    fn is_core_identity(&self) -> bool {
        !self.crossfeed_enabled
            && self.convolver.is_none()
            && self.speaker.is_settled_identity()
            && (self.cur_gain - 1.0).abs() < 1e-9
            && (self.target_gain - 1.0).abs() < 1e-9
            && self.sections.iter().all(SlewedSection::is_settled_identity)
    }

    #[inline]
    fn process_frame_f64(&mut self, x: [f64; 2]) -> [f64; 2] {
        let y = self.core_frame(x);
        self.finalize_frame(y)
    }

    /// Gain, PEQ, convolution, HeadSpace and speaker alignment; output is not clipped.
    #[inline]
    fn core_frame(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        if !self.cur_gain.is_finite() {
            self.cur_gain = if self.target_gain.is_finite() { self.target_gain } else { 1.0 };
        }
        self.cur_gain += self.slew_alpha * (self.target_gain - self.cur_gain);
        x[0] = if x[0].is_finite() { x[0] * self.cur_gain } else { 0.0 };
        x[1] = if x[1].is_finite() { x[1] * self.cur_gain } else { 0.0 };
        for sec in &mut self.sections {
            sec.slew(self.slew_alpha);
            if sec.bypass {
                continue;
            }
            for ch in 0..2 {
                let y = sec.cur.b0 * x[ch] + sec.z1[ch];
                let z1 = sec.cur.b1 * x[ch] - sec.cur.a1 * y + sec.z2[ch];
                let z2 = sec.cur.b2 * x[ch] - sec.cur.a2 * y;
                if y.is_finite() && z1.is_finite() && z2.is_finite() {
                    (sec.z1[ch], sec.z2[ch], x[ch]) = (z1, z2, y);
                } else {
                    (sec.z1[ch], sec.z2[ch], x[ch]) = (0.0, 0.0, 0.0);
                }
            }
        }
        if let Some(ref mut conv) = self.convolver {
            x = conv.process_frame(x);
        }
        if self.crossfeed_enabled {
            x = self.headspace.process_frame(x);
        }
        if !self.speaker.is_settled_identity() {
            x = self.speaker.process_frame(x);
        }
        x
    }

    /// Clip guard then requantisation: always the last thing that touches a sample.
    #[inline]
    fn finalize_frame(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        for (ch, s) in x.iter_mut().enumerate() {
            if !s.is_finite() {
                *s = 0.0;
            } else if s.abs() > 1.0 {
                self.clipped_samples = self.clipped_samples.saturating_add(1);
                *s = s.clamp(-1.0, 1.0);
            }
            // Requantise last so the DAC receives exact target-word-length samples.
            if self.dither_24bit {
                *s = self.dither.process(*s, ch);
            }
        }
        x
    }

    pub fn process_stereo_f32(&mut self, interleaved: &mut [f32]) {
        if interleaved.len() < 2 {
            return;
        }
        let started = Instant::now();
        let mut peak = [0.0_f32; 2];
        if self.is_unity_bypass() {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                for (ch, slot) in frame.iter_mut().enumerate() {
                    let s = if slot.is_finite() { *slot } else { 0.0 };
                    *slot = if s.abs() > 1.0 {
                        self.clipped_samples = self.clipped_samples.saturating_add(1);
                        s.clamp(-1.0, 1.0)
                    } else {
                        s
                    };
                    peak[ch] = peak[ch].max(slot.abs());
                }
            }
        } else {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                let y = self.process_frame_f64([f64::from(frame[0]), f64::from(frame[1])]);
                (frame[0], frame[1]) = (y[0] as f32, y[1] as f32);
                peak[0] = peak[0].max(frame[0].abs());
                peak[1] = peak[1].max(frame[1].abs());
            }
        }
        self.finish_block(interleaved, peak, started);
    }

    /// Like [`Self::process_stereo_f32`], with `insert` (an external plugin chain) run on the
    /// unclipped signal between the core stages and the clip guard + dither.
    pub fn process_stereo_f32_with(&mut self, interleaved: &mut [f32], insert: &mut dyn FnMut(&mut [f32])) {
        if interleaved.len() < 2 {
            return;
        }
        let started = Instant::now();
        if !self.is_core_identity() {
            for frame in interleaved.as_chunks_mut::<2>().0 {
                let y = self.core_frame([f64::from(frame[0]), f64::from(frame[1])]);
                (frame[0], frame[1]) = (y[0] as f32, y[1] as f32);
            }
        }
        insert(interleaved);
        let mut peak = [0.0_f32; 2];
        for frame in interleaved.as_chunks_mut::<2>().0 {
            let y = self.finalize_frame([f64::from(frame[0]), f64::from(frame[1])]);
            (frame[0], frame[1]) = (y[0] as f32, y[1] as f32);
            peak[0] = peak[0].max(frame[0].abs());
            peak[1] = peak[1].max(frame[1].abs());
        }
        self.finish_block(interleaved, peak, started);
    }

    fn finish_block(&mut self, interleaved: &[f32], peak: [f32; 2], started: Instant) {
        self.peak_lr = peak;
        self.meter.ingest_stereo_f32(interleaved);
        let audio_secs = (interleaved.len() / 2) as f64 / self.sample_rate;
        self.last_headroom_x = (audio_secs / started.elapsed().as_secs_f64().max(1e-7)).clamp(1.0, 999.0) as f32;
    }
}
