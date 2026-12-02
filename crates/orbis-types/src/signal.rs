mod dsp;
#[cfg(test)]
mod tests;

pub use dsp::DspConfig;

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
