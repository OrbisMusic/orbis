mod render;

use crate::{HeadSpace, MeterTap, MeterWriter, PartitionedConvolver, Requantizer, SlewedSection, SpeakerSetupProcessor};
use orbis_types::{BiquadCoeffs, DspConfig, MAX_PEQ_BANDS};
use std::sync::Arc;

pub struct DspProcessor {
    sample_rate: f64,
    slew_alpha: f64,
    cur_gain: f64,
    target_gain: f64,
    loudness_gain_db: f64,
    /// The preamp and linear volume `target_gain` was last built from, so a new loudness gain can rebuild it alone.
    preamp_db: f64,
    linear_volume: f64,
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
            preamp_db: 0.0,
            linear_volume: 1.0,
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
        // The gain takes effect at once (a gapless swap must not play the next track at the previous one's gain until the next config arrives).
        self.rebuild_target_gain();
    }

    fn rebuild_target_gain(&mut self) {
        let total_db = (self.preamp_db + self.loudness_gain_db).clamp(-36.0, 12.0);
        self.target_gain = (10.0_f64.powf(total_db / 20.0) * self.linear_volume.clamp(0.0, 1.0)).clamp(0.0, 4.0);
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
        (self.preamp_db, self.linear_volume) = (preamp_db, vol);
        self.rebuild_target_gain();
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
}
