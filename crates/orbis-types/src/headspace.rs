use serde::{Deserialize, Serialize};

/// HeadSpace binaural crossfeed: a spherical-head model of two speakers in a room, rendered on headphones.
/// On/off lives in `DspConfig::crossfeed_enabled`; these are the shaping parameters.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct HeadSpaceConfig {
    /// Full speaker spread in degrees (60 = classic equilateral stereo triangle, ±30°).
    pub angle_deg: f64,
    /// Contralateral (crossfeed) level, 0..1.
    pub amount: f64,
    /// Early room reflection level, 0..1.
    pub reflector: f64,
    /// Per-band trims on top of the head model, 0..1.5 (1 = physical model).
    pub band_low: f64,
    pub band_mid: f64,
    pub band_high: f64,
    pub treble_db: f64,
    pub treble_hz: f64,
    pub bass_db: f64,
    pub bass_hz: f64,
}

impl Default for HeadSpaceConfig {
    fn default() -> Self {
        Self {
            angle_deg: 60.0,
            amount: 0.7,
            reflector: 0.25,
            band_low: 1.0,
            band_mid: 1.0,
            band_high: 1.0,
            treble_db: 0.0,
            treble_hz: 10_000.0,
            bass_db: 0.0,
            bass_hz: 100.0,
        }
    }
}

impl HeadSpaceConfig {
    pub const ANGLE_RANGE: (f64, f64) = (10.0, 120.0);
    pub const BAND_MAX: f64 = 1.5;
    pub const SHELF_DB: f64 = 6.0;
    /// Crossover points of the per-band trims.
    pub const LOW_MID_HZ: f64 = 800.0;
    pub const MID_HIGH_HZ: f64 = 4_000.0;

    /// Worst-case level rise (dB) for correlated content: a positive shelf, or a mid/high trim above
    /// the low trim (output is normalised to unity on mono bass). Feeds the anti-clip preamp.
    pub fn max_boost_db(&self) -> f64 {
        let c = self.sanitized();
        let shelf = c.treble_db.max(c.bass_db).max(0.0);
        let r = c.reflector * 0.5;
        let top = c.band_low.max(c.band_mid).max(c.band_high);
        shelf + 20.0 * ((1.0 + c.amount * top + r) / (1.0 + c.amount * c.band_low + r)).log10()
    }

    pub fn sanitized(self) -> Self {
        let fin = |v: f64, d: f64| if v.is_finite() { v } else { d };
        let d = Self::default();
        Self {
            angle_deg: fin(self.angle_deg, d.angle_deg).clamp(Self::ANGLE_RANGE.0, Self::ANGLE_RANGE.1),
            amount: fin(self.amount, d.amount).clamp(0.0, 1.0),
            reflector: fin(self.reflector, d.reflector).clamp(0.0, 1.0),
            band_low: fin(self.band_low, 1.0).clamp(0.0, Self::BAND_MAX),
            band_mid: fin(self.band_mid, 1.0).clamp(0.0, Self::BAND_MAX),
            band_high: fin(self.band_high, 1.0).clamp(0.0, Self::BAND_MAX),
            treble_db: fin(self.treble_db, 0.0).clamp(-Self::SHELF_DB, Self::SHELF_DB),
            treble_hz: fin(self.treble_hz, d.treble_hz).clamp(2_000.0, 16_000.0),
            bass_db: fin(self.bass_db, 0.0).clamp(-Self::SHELF_DB, Self::SHELF_DB),
            bass_hz: fin(self.bass_hz, d.bass_hz).clamp(30.0, 300.0),
        }
    }
}

/// Target word length the dither quantises to. Match it to the DAC's real resolution.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DitherBits {
    Bits16,
    Bits20,
    #[default]
    Bits24,
}

impl DitherBits {
    pub fn bits(self) -> u32 {
        match self {
            Self::Bits16 => 16,
            Self::Bits20 => 20,
            Self::Bits24 => 24,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Bits16 => "16-bit",
            Self::Bits20 => "20-bit",
            Self::Bits24 => "24-bit",
        }
    }
}

/// Spectral shaping of the requantisation noise.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoiseShaping {
    /// Flat TPDF: no shaping.
    #[default]
    Off,
    /// 1st-order high-pass error feedback: gentle, safe at every rate.
    Light,
    /// 9-tap psychoacoustic (F-weighted) shaping; lowest audible noise at 44.1/48 kHz.
    Psychoacoustic,
}

impl NoiseShaping {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Flat",
            Self::Light => "Light",
            Self::Psychoacoustic => "Psychoacoustic",
        }
    }
}

/// Enabled by `DspConfig::dither_24bit` (name kept for config/API compatibility).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct DitherConfig {
    pub bits: DitherBits,
    pub shaping: NoiseShaping,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::DspConfig;

    #[test]
    fn configs_saved_before_headspace_still_load_with_defaults() {
        let old = r#"{"preamp_db":-2.0,"bands":[],"crossfeed_enabled":true,"dither_24bit":true,"preset_name":"Mine"}"#;
        let cfg: DspConfig = serde_json::from_str(old).expect("legacy config");
        assert_eq!(cfg.headspace, HeadSpaceConfig::default());
        assert_eq!(cfg.dither, DitherConfig::default());
        let partial: HeadSpaceConfig = serde_json::from_str(r#"{"angle_deg":90}"#).unwrap();
        assert_eq!(partial.angle_deg, 90.0);
        assert_eq!(partial.amount, HeadSpaceConfig::default().amount);
    }

    #[test]
    fn sanitize_clamps_hostile_values_and_boost_tracks_risky_settings() {
        let c = HeadSpaceConfig { angle_deg: f64::NAN, amount: 9.0, treble_db: 40.0, ..Default::default() }.sanitized();
        assert_eq!(c.angle_deg, 60.0);
        assert_eq!(c.amount, 1.0);
        assert_eq!(c.treble_db, HeadSpaceConfig::SHELF_DB);
        assert!(HeadSpaceConfig::default().max_boost_db().abs() < 1e-9);
        let hot = HeadSpaceConfig { band_mid: 1.5, bass_db: 3.0, ..Default::default() };
        assert!(hot.max_boost_db() > 3.0);
    }
}
