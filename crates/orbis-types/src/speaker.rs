use serde::{Deserialize, Serialize};

/// Real-time PCM-to-DSD 1-bit Sigma-Delta Modulation target (emitted over DoP v1.1 when Exclusive DoP DAC is locked).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DsdModulatorMode {
    #[default]
    Off,
    Dsd64DoP,
    Dsd128DoP,
}

impl DsdModulatorMode {
    pub fn dop_carrier_rate(self) -> Option<u32> {
        match self {
            Self::Off => None,
            Self::Dsd64DoP => Some(176_400),
            Self::Dsd128DoP => Some(352_800),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dsd64DoP => "DSD64 DoP",
            Self::Dsd128DoP => "DSD128 DoP",
        }
    }
}

/// Per-channel speaker & room alignment controls (trim, acoustic delay, polarity invert, L/R swap).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SpeakerSetupConfig {
    pub trim_l_db: f64,
    pub trim_r_db: f64,
    pub delay_l_ms: f64,
    pub delay_r_ms: f64,
    pub invert_l: bool,
    pub invert_r: bool,
    pub swap_lr: bool,
}

impl SpeakerSetupConfig {
    pub const MAX_DELAY_MS: f64 = 50.0;

    pub fn sanitized(self) -> Self {
        let fin = |v: f64| if v.is_finite() { v } else { 0.0 };
        Self {
            trim_l_db: fin(self.trim_l_db).clamp(-12.0, 6.0),
            trim_r_db: fin(self.trim_r_db).clamp(-12.0, 6.0),
            delay_l_ms: fin(self.delay_l_ms).clamp(0.0, Self::MAX_DELAY_MS),
            delay_r_ms: fin(self.delay_r_ms).clamp(0.0, Self::MAX_DELAY_MS),
            invert_l: self.invert_l,
            invert_r: self.invert_r,
            swap_lr: self.swap_lr,
        }
    }

    pub fn is_identity(&self) -> bool {
        self.trim_l_db.is_finite()
            && self.trim_r_db.is_finite()
            && self.delay_l_ms.is_finite()
            && self.delay_r_ms.is_finite()
            && self.trim_l_db.abs() < 1e-6
            && self.trim_r_db.abs() < 1e-6
            && self.delay_l_ms.abs() < 1e-6
            && self.delay_r_ms.abs() < 1e-6
            && !self.invert_l
            && !self.invert_r
            && !self.swap_lr
    }

    /// Maximum positive channel trim (dB) that anti-clip headroom must offset.
    pub fn max_positive_trim_db(&self) -> f64 {
        let l = if self.trim_l_db.is_finite() { self.trim_l_db.max(0.0) } else { 0.0 };
        let r = if self.trim_r_db.is_finite() { self.trim_r_db.max(0.0) } else { 0.0 };
        l.max(r)
    }
}
