use crate::speaker::{DsdModulatorMode, SpeakerSetupConfig};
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
        self.stages.iter().map(|s| s.tier).max().unwrap_or(IntegrityTier::BitPerfect)
    }

    /// First stage that alters the bits; `None` means bit-perfect end to end.
    pub fn bit_perfect_breaker(&self) -> Option<&ChainStage> {
        self.stages.iter().find(|s| s.tier != IntegrityTier::BitPerfect)
    }
}

#[cfg(test)]
mod ledger_tests {
    use super::*;

    #[test]
    fn breaker_is_first_non_bitperfect_stage() {
        let st = |title: &str, tier| ChainStage { icon: String::new(), title: title.into(), detail: String::new(), tier };
        let mut l = FidelityLedger {
            stages: vec![st("Src", IntegrityTier::BitPerfect), st("DSP", IntegrityTier::StudioDsp64), st("Out", IntegrityTier::SystemResampled)],
            compute_headroom_x: 1.0,
            clipped_samples: 0,
        };
        assert_eq!(l.bit_perfect_breaker().map(|s| s.title.as_str()), Some("DSP"));
        l.stages.retain(|s| s.tier == IntegrityTier::BitPerfect);
        assert!(l.bit_perfect_breaker().is_none());
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PeqFilterKind {
    #[default]
    Peak,
    LowShelf,
    HighShelf,
}

impl PeqFilterKind {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Peak => "PK",
            Self::LowShelf => "LS",
            Self::HighShelf => "HS",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Peak => Self::LowShelf,
            Self::LowShelf => Self::HighShelf,
            Self::HighShelf => Self::Peak,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PeqBand {
    pub freq_hz: f64,
    pub gain_db: f64,
    pub q: f64,
    pub enabled: bool,
    #[serde(default)]
    pub kind: PeqFilterKind,
}

impl PeqBand {
    pub fn peaking(freq_hz: f64, gain_db: f64, q: f64, enabled: bool) -> Self {
        Self { freq_hz, gain_db, q, enabled, kind: PeqFilterKind::Peak }
    }

    pub fn clamped(self) -> Self {
        let finite = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
        Self {
            freq_hz: finite(self.freq_hz, 1_000.0).clamp(20.0, 20_000.0),
            gain_db: finite(self.gain_db, 0.0).clamp(-15.0, 15.0),
            q: finite(self.q, 1.0).clamp(0.1, 18.0),
            enabled: self.enabled,
            kind: self.kind,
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpsampleMode {
    #[default]
    Off,
    MaxPcmPow2,
}

pub const MAX_PEQ_BANDS: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DspConfig {
    pub preamp_db: f64,
    pub bands: Vec<PeqBand>,
    pub crossfeed_enabled: bool,
    pub dither_24bit: bool,
    #[serde(default)]
    pub loudness_norm: LoudnessNormMode,
    #[serde(default)]
    pub upsample_mode: UpsampleMode,
    #[serde(default)]
    pub dsd_modulator: DsdModulatorMode,
    #[serde(default)]
    pub speaker: SpeakerSetupConfig,
    #[serde(default)]
    pub crossfade_secs: u8,
    #[serde(default)]
    pub headspace: crate::HeadSpaceConfig,
    #[serde(default)]
    pub dither: crate::DitherConfig,
    pub preset_name: String,
}

impl Default for DspConfig {
    fn default() -> Self {
        Self {
            preamp_db: 0.0,
            bands: Self::iso_ten_band_flat(),
            crossfeed_enabled: false,
            dither_24bit: false,
            loudness_norm: LoudnessNormMode::Off,
            upsample_mode: UpsampleMode::Off,
            dsd_modulator: DsdModulatorMode::Off,
            speaker: SpeakerSetupConfig::default(),
            crossfade_secs: 0,
            headspace: crate::HeadSpaceConfig::default(),
            dither: crate::DitherConfig::default(),
            preset_name: "Bypass (Bit-Exact)".into(),
        }
    }
}

impl DspConfig {
    pub fn iso_ten_band_flat() -> Vec<PeqBand> {
        [31.0, 62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0].into_iter().map(|f| PeqBand::peaking(f, 0.0, 1.41, true)).collect()
    }

    pub fn sanitized(&self) -> Self {
        let preamp_db = if self.preamp_db.is_finite() { self.preamp_db.clamp(-24.0, 12.0) } else { 0.0 };
        Self {
            preamp_db,
            bands: self.bands.iter().take(MAX_PEQ_BANDS).copied().map(PeqBand::clamped).collect(),
            crossfeed_enabled: self.crossfeed_enabled,
            dither_24bit: self.dither_24bit,
            loudness_norm: self.loudness_norm,
            upsample_mode: self.upsample_mode,
            dsd_modulator: self.dsd_modulator,
            speaker: self.speaker.sanitized(),
            crossfade_secs: self.crossfade_secs.min(10),
            headspace: self.headspace.sanitized(),
            dither: self.dither,
            preset_name: self.preset_name.chars().take(128).collect(),
        }
    }

    pub fn is_identity(&self) -> bool {
        self.preamp_db.is_finite()
            && self.preamp_db.abs() < 1e-6
            && !self.crossfeed_enabled
            && !self.dither_24bit
            && self.loudness_norm == LoudnessNormMode::Off
            && self.upsample_mode == UpsampleMode::Off
            && self.dsd_modulator == DsdModulatorMode::Off
            && self.speaker.is_identity()
            && self.bands.iter().take(MAX_PEQ_BANDS).all(|b| !b.enabled || (b.gain_db.is_finite() && b.gain_db.abs() < 1e-6))
    }

    /// Applies an EQ/preamp preset while preserving hardware DAC, room speaker, R128, and crossfade settings.
    pub fn with_eq_preset(&self, mut preset: Self) -> Self {
        preset.upsample_mode = self.upsample_mode;
        preset.dsd_modulator = self.dsd_modulator;
        preset.speaker = self.speaker;
        preset.loudness_norm = self.loudness_norm;
        preset.crossfade_secs = self.crossfade_secs;
        preset.headspace = self.headspace;
        preset.dither = self.dither;
        preset
    }

    /// Hardware tweeter safety interlock: DoP (`0x05`/`0xFA`) forbids digital attenuation or DSP.
    pub fn resolve_stream_mode(&self, is_dsd: bool, vol_mode: VolumeMode, vol_pct: u8) -> StreamMode {
        self.resolve_stream_mode_checked(is_dsd, vol_mode, vol_pct, false, false)
    }

    /// Full safety interlock accounting for software mute and active convolution IR.
    pub fn resolve_stream_mode_checked(&self, is_dsd: bool, vol_mode: VolumeMode, vol_pct: u8, muted: bool, convolver_active: bool) -> StreamMode {
        if muted || convolver_active {
            return StreamMode::ActiveDspF64;
        }
        let unity_vol = matches!(vol_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) || (vol_pct == 100 && self.is_identity());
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
                PeqBand { freq_hz: 95.0, gain_db: 2.2, q: 0.75, enabled: true, kind: PeqFilterKind::LowShelf },
                PeqBand::peaking(240.0, 0.8, 1.0, true),
                PeqBand::peaking(3_200.0, -1.6, 1.4, true),
                PeqBand { freq_hz: 7_500.0, gain_db: -1.2, q: 0.9, enabled: true, kind: PeqFilterKind::HighShelf },
            ],
            crossfeed_enabled: true,
            dither_24bit: true,
            preset_name: "Late Night Warmth + Crossfeed".into(),
            ..Default::default()
        }
    }

    pub fn studio_reference_eq() -> Self {
        Self {
            preamp_db: -1.8,
            bands: vec![
                PeqBand { freq_hz: 60.0, gain_db: 1.5, q: 0.7, enabled: true, kind: PeqFilterKind::LowShelf },
                PeqBand::peaking(1_800.0, 1.0, 1.2, true),
                PeqBand::peaking(6_000.0, -1.5, 1.8, true),
            ],
            crossfeed_enabled: false,
            dither_24bit: true,
            preset_name: "Reference Headphone Target".into(),
            ..Default::default()
        }
    }
}
