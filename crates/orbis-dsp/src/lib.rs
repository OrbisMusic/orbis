pub mod biquad;
pub mod convolution;
pub mod crossfeed;
pub mod dither;
pub mod dsd_pcm;
pub mod meter_tap;
mod processing;
pub mod resampler;
mod vdsp_fft;

pub use biquad::{BiquadCoeffs, SlewedSection, magnitude_response_curve, parse_autoeq_parametric};
pub use convolution::PartitionedConvolver;
pub use crossfeed::{Bs2bCrossfeed, Bs2bPreset};
pub use dither::TpdfDither24;
pub use dsd_pcm::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, DoPPacker, DsdToPcm64};
pub use meter_tap::{MeterTap, MeterWriter};
pub use resampler::SincResampler;

use arc_swap::ArcSwap;
use orbis_types::{DspConfig, MAX_PEQ_BANDS};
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
    last_bands: Vec<orbis_types::PeqBand>,
    crossfeed_enabled: bool,
    bs2b_preset: Bs2bPreset,
    bs2b: Bs2bCrossfeed,
    convolver: Option<PartitionedConvolver>,
    dither_24bit: bool,
    dither: TpdfDither24,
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
        let slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let tap = Arc::new(MeterTap::new());
        let shared = Arc::new(ArcSwap::from_pointee(SharedParams {
            cfg: cfg.clone(),
            linear_volume: initial_volume,
            loudness_gain_db: 0.0,
        }));
        let init_bands: Vec<_> = cfg
            .bands
            .iter()
            .take(MAX_PEQ_BANDS)
            .copied()
            .map(orbis_types::PeqBand::clamped)
            .collect();
        let mut proc = Self {
            sample_rate: sr,
            slew_alpha,
            cur_gain: 1.0,
            target_gain: 1.0,
            loudness_gain_db: 0.0,
            sections: vec![SlewedSection::default(); init_bands.len().clamp(8, MAX_PEQ_BANDS)],
            last_bands: init_bands,
            crossfeed_enabled: false,
            bs2b_preset: Bs2bPreset::Default,
            bs2b: Bs2bCrossfeed::new(sr, Bs2bPreset::Default),
            convolver: None,
            dither_24bit: false,
            dither: TpdfDither24::default(),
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

    pub fn update_params_lockfree(
        &self,
        cfg: DspConfig,
        linear_volume: f64,
        loudness_gain_db: f64,
    ) {
        self.shared_params.store(Arc::new(SharedParams {
            cfg,
            linear_volume,
            loudness_gain_db,
        }));
        self.param_epoch.fetch_add(1, Ordering::Release);
    }

    pub fn set_loudness_gain_db(&mut self, gain_db: f64) {
        self.loudness_gain_db = if gain_db.is_finite() {
            gain_db.clamp(-24.0, 12.0)
        } else {
            0.0
        };
    }

    pub fn set_bs2b_preset(&mut self, preset: Bs2bPreset) {
        self.bs2b_preset = preset;
        self.bs2b = Bs2bCrossfeed::new(self.sample_rate, preset);
    }

    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = f64::from(sample_rate.max(8_000));
        self.sample_rate = sr;
        self.slew_alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        self.bs2b = Bs2bCrossfeed::new(sr, self.bs2b_preset);
        for (i, sec) in self.sections.iter_mut().enumerate() {
            sec.target = self
                .last_bands
                .get(i)
                .copied()
                .map(|b| BiquadCoeffs::peaking(b, sr))
                .unwrap_or_default();
            sec.cur = sec.target;
        }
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

    pub fn has_impulse_response(&self) -> bool {
        self.convolver.is_some()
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
        let preamp_db = if cfg.preamp_db.is_finite() {
            cfg.preamp_db.clamp(-24.0, 12.0)
        } else {
            0.0
        };
        let vol = if linear_volume.is_finite() {
            linear_volume
        } else {
            0.0
        };
        let total_db = (preamp_db + self.loudness_gain_db).clamp(-36.0, 12.0);
        self.target_gain = (10.0_f64.powf(total_db / 20.0) * vol.clamp(0.0, 1.0)).clamp(0.0, 4.0);
        if !self.cur_gain.is_finite() {
            self.cur_gain = self.target_gain;
        }
        self.crossfeed_enabled = cfg.crossfeed_enabled;
        self.dither_24bit = cfg.dither_24bit;
        let capped: Vec<_> = cfg
            .bands
            .iter()
            .take(MAX_PEQ_BANDS)
            .copied()
            .map(orbis_types::PeqBand::clamped)
            .collect();
        if capped.len() > self.sections.len() {
            self.sections
                .resize(capped.len().min(MAX_PEQ_BANDS), SlewedSection::default());
        } else if self.sections.len() > MAX_PEQ_BANDS {
            self.sections.truncate(MAX_PEQ_BANDS);
        }
        for (i, sec) in self.sections.iter_mut().enumerate() {
            sec.target = capped
                .get(i)
                .copied()
                .map(|b| BiquadCoeffs::peaking(b, self.sample_rate))
                .unwrap_or_default();
        }
        self.last_bands = capped;
    }
}
