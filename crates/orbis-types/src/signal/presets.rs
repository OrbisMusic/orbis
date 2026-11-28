use super::{DspConfig, LoudnessNormMode, PeqBand};

impl DspConfig {
    pub fn warm_late_night() -> Self {
        Self {
            preamp_db: -2.5,
            bands: vec![
                PeqBand {
                    freq_hz: 95.0,
                    gain_db: 2.2,
                    q: 0.75,
                    enabled: true,
                },
                PeqBand {
                    freq_hz: 240.0,
                    gain_db: 0.8,
                    q: 1.0,
                    enabled: true,
                },
                PeqBand {
                    freq_hz: 3_200.0,
                    gain_db: -1.6,
                    q: 1.4,
                    enabled: true,
                },
                PeqBand {
                    freq_hz: 7_500.0,
                    gain_db: -1.2,
                    q: 0.9,
                    enabled: true,
                },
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
                PeqBand {
                    freq_hz: 60.0,
                    gain_db: 1.5,
                    q: 0.7,
                    enabled: true,
                },
                PeqBand {
                    freq_hz: 1_800.0,
                    gain_db: 1.0,
                    q: 1.2,
                    enabled: true,
                },
                PeqBand {
                    freq_hz: 6_000.0,
                    gain_db: -1.5,
                    q: 1.8,
                    enabled: true,
                },
            ],
            crossfeed_enabled: false,
            dither_24bit: true,
            loudness_norm: LoudnessNormMode::Off,
            preset_name: "Reference Headphone Target".into(),
        }
    }
}
