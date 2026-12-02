use crate::i18n::t;
use gpui::{Bounds, Pixels};
use orbis_types::{HeadSpaceConfig, LocaleId};
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HsParam {
    Angle,
    Amount,
    Reflector,
    Treble,
    TrebleHz,
    Bass,
    BassHz,
    Low,
    Mid,
    High,
}

const PARAMS: usize = 10;

thread_local! {
    /// Last painted track bounds per slider, and the stage; written at prepaint, read by drags.
    pub(super) static TRACKS: RefCell<[Option<Bounds<Pixels>>; PARAMS]> = const { RefCell::new([None; PARAMS]) };
    pub(super) static STAGE: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
}

impl HsParam {
    pub(super) fn idx(self) -> usize {
        self as usize
    }

    pub(super) fn range(self) -> (f64, f64) {
        match self {
            Self::Angle => HeadSpaceConfig::ANGLE_RANGE,
            Self::Amount | Self::Reflector => (0.0, 1.0),
            Self::Low | Self::Mid | Self::High => (0.0, HeadSpaceConfig::BAND_MAX),
            Self::Treble | Self::Bass => (-HeadSpaceConfig::SHELF_DB, HeadSpaceConfig::SHELF_DB),
            Self::TrebleHz => (2_000.0, 16_000.0),
            Self::BassHz => (30.0, 300.0),
        }
    }

    pub(super) fn is_log(self) -> bool {
        matches!(self, Self::TrebleHz | Self::BassHz)
    }
    pub(super) fn is_bipolar(self) -> bool {
        matches!(self, Self::Treble | Self::Bass)
    }

    pub(super) fn get(self, c: &HeadSpaceConfig) -> f64 {
        match self {
            Self::Angle => c.angle_deg,
            Self::Amount => c.amount,
            Self::Reflector => c.reflector,
            Self::Treble => c.treble_db,
            Self::TrebleHz => c.treble_hz,
            Self::Bass => c.bass_db,
            Self::BassHz => c.bass_hz,
            Self::Low => c.band_low,
            Self::Mid => c.band_mid,
            Self::High => c.band_high,
        }
    }

    pub(super) fn set(self, c: &mut HeadSpaceConfig, v: f64) {
        let (lo, hi) = self.range();
        let v = v.clamp(lo, hi);
        let snapped = match self {
            Self::Angle => v.round(),
            Self::Treble | Self::Bass => (v * 10.0).round() / 10.0,
            Self::TrebleHz => (v / 100.0).round() * 100.0,
            Self::BassHz => v.round(),
            _ => (v * 100.0).round() / 100.0,
        };
        let slot = match self {
            Self::Angle => &mut c.angle_deg,
            Self::Amount => &mut c.amount,
            Self::Reflector => &mut c.reflector,
            Self::Treble => &mut c.treble_db,
            Self::TrebleHz => &mut c.treble_hz,
            Self::Bass => &mut c.bass_db,
            Self::BassHz => &mut c.bass_hz,
            Self::Low => &mut c.band_low,
            Self::Mid => &mut c.band_mid,
            Self::High => &mut c.band_high,
        };
        *slot = snapped;
    }

    pub(super) fn label(self, loc: LocaleId) -> &'static str {
        t(
            loc,
            match self {
                Self::Angle => "hs.angle",
                Self::Amount => "hs.amount",
                Self::Reflector => "hs.reflector",
                Self::Treble => "hs.treble",
                Self::TrebleHz => "hs.freq",
                Self::Bass => "hs.bass",
                Self::BassHz => "hs.freq",
                Self::Low => "hs.low",
                Self::Mid => "hs.mid",
                Self::High => "hs.high",
            },
        )
    }

    pub(super) fn format(self, v: f64) -> String {
        match self {
            Self::Angle => format!("{v:.0}°"),
            Self::Treble | Self::Bass => format!("{v:+.1} dB"),
            Self::TrebleHz => format!("{:.1} kHz", v / 1000.0),
            Self::BassHz => format!("{v:.0} Hz"),
            _ => format!("{:.0}%", v * 100.0),
        }
    }

    pub(super) fn to_unit(self, v: f64) -> f32 {
        let (lo, hi) = self.range();
        let t = if self.is_log() { (v / lo).ln() / (hi / lo).ln() } else { (v - lo) / (hi - lo) };
        t.clamp(0.0, 1.0) as f32
    }

    pub(super) fn value_at(self, t: f32) -> f64 {
        let (lo, hi) = self.range();
        let t = f64::from(t.clamp(0.0, 1.0));
        if self.is_log() { lo * (hi / lo).powf(t) } else { lo + t * (hi - lo) }
    }
}
