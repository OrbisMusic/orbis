use orbis_db::OrbisDb;
use orbis_dsp::{BiquadCoeffs, magnitude_response_curve};
use orbis_types::{DspConfig, GearProfile, MAX_PEQ_BANDS, PeqBand};

/// Manages per-headphone/speaker/DAC Gear Profiles with automatic anti-clip preamp headroom.
pub struct GearProfileStore {
    profiles: Vec<GearProfile>,
}

impl Default for GearProfileStore {
    fn default() -> Self {
        Self::new()
    }
}

impl GearProfileStore {
    pub fn new() -> Self {
        Self { profiles: builtin_gear_profiles() }
    }

    pub fn load_with_db(db: &OrbisDb) -> Self {
        let mut store = Self::new();
        if let Ok(saved) = db.list_gear_profiles() {
            for p in saved {
                store.upsert(p);
            }
        }
        store
    }

    pub fn list(&self) -> &[GearProfile] {
        &self.profiles
    }

    pub fn get(&self, id: &str) -> Option<&GearProfile> {
        self.profiles.iter().find(|p| p.id.eq_ignore_ascii_case(id) || p.name.eq_ignore_ascii_case(id))
    }

    pub fn upsert(&mut self, mut profile: GearProfile) {
        enforce_safe_headroom(&mut profile.dsp);
        if let Some(slot) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
            *slot = profile;
        } else {
            self.profiles.push(profile);
        }
    }
}

/// Computes minimum safe negative preamp (dB) from true peak PEQ magnitude response plus speaker trim + 0.5 dB margin.
pub fn required_headroom_db(dsp: &DspConfig) -> f64 {
    const EVAL_SR: f64 = 96_000.0;
    let coeffs: Vec<BiquadCoeffs> = dsp
        .bands
        .iter()
        .take(MAX_PEQ_BANDS)
        .copied()
        .map(|b| BiquadCoeffs::from_band(b.clamped(), EVAL_SR))
        .collect();
    let mut peak_eq_db = magnitude_response_curve(&dsp.bands, EVAL_SR as u32, 128)
        .into_iter()
        .map(|(_, db)| f64::from(db))
        .fold(0.0_f64, f64::max);
    for f in [5.0_f64, 20.0, 20_000.0, 24_000.0]
        .into_iter()
        .chain(dsp.bands.iter().take(MAX_PEQ_BANDS).filter(|b| b.enabled).map(|b| b.clamped().freq_hz))
    {
        let total: f64 = coeffs.iter().map(|c| c.magnitude_db(f, EVAL_SR)).sum();
        if total.is_finite() {
            peak_eq_db = peak_eq_db.max(total);
        }
    }
    let peak_boost = peak_eq_db + dsp.speaker.sanitized().max_positive_trim_db();
    if peak_boost > 1e-6 {
        -(((peak_boost + 0.5) * 10.0).ceil() / 10.0).clamp(0.0, 24.0)
    } else {
        0.0
    }
}

/// Clamps bands (`<= MAX_PEQ_BANDS`, `-15..=+15 dB`) and enforces peak-curve anti-clip headroom.
pub fn enforce_safe_headroom(dsp: &mut DspConfig) {
    if !dsp.preamp_db.is_finite() {
        dsp.preamp_db = 0.0;
    }
    dsp.preamp_db = dsp.preamp_db.clamp(-24.0, 0.0);
    dsp.speaker = dsp.speaker.sanitized();
    dsp.bands.truncate(MAX_PEQ_BANDS);
    for band in &mut dsp.bands {
        *band = band.clamped();
    }
    let required = required_headroom_db(dsp);
    if dsp.preamp_db > required {
        dsp.preamp_db = required.clamp(-24.0, 0.0);
    }
}

fn builtin_gear_profiles() -> Vec<GearProfile> {
    let mut hd650 = GearProfile {
        id: "hd650-harman".into(),
        name: "Sennheiser HD 650 (Harman Reference)".into(),
        output_device: None,
        resync_delay_ms: 60,
        dsp: DspConfig {
            preamp_db: 0.0,
            bands: vec![
                PeqBand { freq_hz: 45.0, gain_db: 4.5, q: 0.7, enabled: true, kind: orbis_types::PeqFilterKind::LowShelf },
                PeqBand::peaking(210.0, -1.8, 1.1, true),
                PeqBand::peaking(3_500.0, 1.2, 1.8, true),
                PeqBand { freq_hz: 8_200.0, gain_db: 2.0, q: 1.4, enabled: true, kind: orbis_types::PeqFilterKind::HighShelf },
            ],
            crossfeed_enabled: true,
            dither_24bit: true,
            preset_name: "HD 650 Harman".into(),
            ..Default::default()
        },
        loudness_target_lufs: Some(-16.0),
    };
    enforce_safe_headroom(&mut hd650.dsp);

    let mut night = GearProfile {
        id: "late-night".into(),
        name: "Late Night Loudness Contour".into(),
        output_device: None,
        resync_delay_ms: 50,
        dsp: DspConfig::warm_late_night(),
        loudness_target_lufs: Some(-18.0),
    };
    enforce_safe_headroom(&mut night.dsp);

    let flat = GearProfile {
        id: "bit-perfect-dac".into(),
        name: "Bit-Perfect USB DAC Direct".into(),
        output_device: None,
        resync_delay_ms: 100,
        dsp: DspConfig::default(),
        loudness_target_lufs: None,
    };

    vec![flat, hd650, night]
}
