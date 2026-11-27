use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum VolumeMode {
    Fixed,
    DeviceHardware,
    #[default]
    Dsp64Bit,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum StreamMode {
    BitPerfectPcm,
    BitPerfectDoP,
    ActiveDspF64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum IntegrityTier {
    BitPerfect,
    StudioDsp64,
    SystemResampled,
    LossyDecoded,
}

impl IntegrityTier {
    pub fn badge(self) -> &'static str {
        match self {
            Self::BitPerfect => "LOSSLESS",
            Self::StudioDsp64 => "64-BIT DSP",
            Self::SystemResampled => "HIGH QUALITY",
            Self::LossyDecoded => "STANDARD",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::BitPerfect => "Bit-Exact Lossless Source",
            Self::StudioDsp64 => "64-Bit Studio Precision Bus",
            Self::SystemResampled => "CoreAudio Shared Output",
            Self::LossyDecoded => "Perceptual Lossy Source",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChainStage {
    pub icon: String,
    pub title: String,
    pub detail: String,
    pub tier: IntegrityTier,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FidelityLedger {
    pub stages: Vec<ChainStage>,
    pub compute_headroom_x: f32,
    pub clipped_samples: u64,
}

impl FidelityLedger {
    pub fn derive_tier(&self) -> IntegrityTier {
        self.stages
            .iter()
            .map(|s| s.tier)
            .max()
            .unwrap_or(IntegrityTier::BitPerfect)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PeqBand {
    pub freq_hz: f64,
    pub gain_db: f64,
    pub q: f64,
    pub enabled: bool,
}

impl PeqBand {
    pub fn clamped(self) -> Self {
        let finite = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
        Self {
            freq_hz: finite(self.freq_hz, 1_000.0).clamp(20.0, 20_000.0),
            gain_db: finite(self.gain_db, 0.0).clamp(-15.0, 15.0),
            q: finite(self.q, 1.0).clamp(0.1, 18.0),
            enabled: self.enabled,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LoudnessNormMode {
    #[default]
    Off,
    Track,
    Album,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DspConfig {
    pub preamp_db: f64,
    pub bands: Vec<PeqBand>,
    pub crossfeed_enabled: bool,
    pub dither_24bit: bool,
    #[serde(default)]
    pub loudness_norm: LoudnessNormMode,
    pub preset_name: String,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self {
            preamp_db: 0.0,
            bands: vec![
                PeqBand { freq_hz: 80.0, gain_db: 0.0, q: 0.71, enabled: true },
                PeqBand { freq_hz: 250.0, gain_db: 0.0, q: 1.0, enabled: true },
                PeqBand { freq_hz: 1_000.0, gain_db: 0.0, q: 1.0, enabled: true },
                PeqBand { freq_hz: 3_500.0, gain_db: 0.0, q: 1.4, enabled: true },
                PeqBand { freq_hz: 8_000.0, gain_db: 0.0, q: 0.9, enabled: true },
            ],
            crossfeed_enabled: false,
            dither_24bit: false,
            loudness_norm: LoudnessNormMode::Off,
            preset_name: "Bypass (Bit-Exact)".into(),
        }
    }
}

impl DspConfig {
    pub fn is_identity(&self) -> bool {
        self.preamp_db.is_finite()
            && self.preamp_db.abs() < 1e-6
            && !self.crossfeed_enabled
            && !self.dither_24bit
            && self.loudness_norm == LoudnessNormMode::Off
            && self.bands.iter().all(|b| !b.enabled || (b.gain_db.is_finite() && b.gain_db.abs() < 1e-6))
    }

    /// Hardware tweeter safety interlock: DoP (`0x05`/`0xFA`) forbids digital attenuation or DSP.
    pub fn resolve_stream_mode(&self, is_dsd: bool, vol_mode: VolumeMode, vol_pct: u8) -> StreamMode {
        let unity_vol = matches!(vol_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
            || (vol_pct == 100 && self.is_identity());
        if is_dsd {
            if self.is_identity() && matches!(vol_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) {
                StreamMode::BitPerfectDoP
            } else {
                StreamMode::ActiveDspF64
            }
        } else if self.is_identity() && unity_vol {
            StreamMode::BitPerfectPcm
        } else {
            StreamMode::ActiveDspF64
        }
    }

    pub fn warm_late_night() -> Self {
        Self {
            preamp_db: -2.5,
            bands: vec![
                PeqBand { freq_hz: 95.0, gain_db: 2.2, q: 0.75, enabled: true },
                PeqBand { freq_hz: 240.0, gain_db: 0.8, q: 1.0, enabled: true },
                PeqBand { freq_hz: 3_200.0, gain_db: -1.6, q: 1.4, enabled: true },
                PeqBand { freq_hz: 7_500.0, gain_db: -1.2, q: 0.9, enabled: true },
            ],
            crossfeed_enabled: true,
            dither_24bit: true,
            loudness_norm: LoudnessNormMode::Off,
            preset_name: "Late Night Warmth + Crossfeed".into(),
        }
    }

    pub fn studio_reference_eq() -> Self {
        Self {
            preamp_db: -1.8,
            bands: vec![
                PeqBand { freq_hz: 60.0, gain_db: 1.5, q: 0.7, enabled: true },
                PeqBand { freq_hz: 1_800.0, gain_db: 1.0, q: 1.2, enabled: true },
                PeqBand { freq_hz: 6_000.0, gain_db: -1.5, q: 1.8, enabled: true },
            ],
            crossfeed_enabled: false,
            dither_24bit: true,
            loudness_norm: LoudnessNormMode::Off,
            preset_name: "Reference Headphone Target".into(),
        }
    }
}
