use orbis_types::{DspConfig, PeqBand, PeqFilterKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadphoneForm {
    OpenBack,
    Planar,
    ClosedBack,
    Iem,
    Wireless,
}

impl HeadphoneForm {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenBack => "Open-Back",
            Self::Planar => "Planar",
            Self::ClosedBack => "Closed-Back",
            Self::Iem => "IEM",
            Self::Wireless => "Wireless",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HeadphonePreset {
    pub id: &'static str,
    pub brand: &'static str,
    pub model: &'static str,
    pub form: HeadphoneForm,
    pub preamp_db: f64,
    pub bands: Vec<PeqBand>,
}

impl HeadphonePreset {
    pub fn display_name(&self) -> String {
        format!("{} {}", self.brand, self.model)
    }

    pub fn to_dsp_config(&self) -> DspConfig {
        DspConfig {
            preamp_db: self.preamp_db,
            bands: self.bands.clone(),
            crossfeed_enabled: false,
            dither_24bit: true,
            preset_name: self.display_name(),
            ..Default::default()
        }
    }
}

fn ls(freq_hz: f64, gain_db: f64, q: f64) -> PeqBand {
    PeqBand { freq_hz, gain_db, q, enabled: true, kind: PeqFilterKind::LowShelf }
}
fn hs(freq_hz: f64, gain_db: f64, q: f64) -> PeqBand {
    PeqBand { freq_hz, gain_db, q, enabled: true, kind: PeqFilterKind::HighShelf }
}
fn pk(freq_hz: f64, gain_db: f64, q: f64) -> PeqBand {
    PeqBand::peaking(freq_hz, gain_db, q, true)
}

/// Curated built-in studio calibration curves (Peak + Low-Shelf + High-Shelf) with safe negative preamp headroom.
pub fn builtin_headphone_catalog() -> Vec<HeadphonePreset> {
    vec![
        HeadphonePreset {
            id: "hd600",
            brand: "Sennheiser",
            model: "HD 600",
            form: HeadphoneForm::OpenBack,
            preamp_db: -6.0,
            bands: vec![ls(85.0, 5.5, 0.71), pk(160.0, -1.6, 1.1), pk(3_400.0, -2.0, 2.2), hs(9_500.0, 1.5, 0.71)],
        },
        HeadphonePreset {
            id: "hd650",
            brand: "Sennheiser",
            model: "HD 650 / 6XX",
            form: HeadphoneForm::OpenBack,
            preamp_db: -6.5,
            bands: vec![ls(95.0, 5.8, 0.71), pk(220.0, -2.2, 1.0), pk(3_600.0, 1.2, 1.8), hs(8_200.0, 2.4, 0.71)],
        },
        HeadphonePreset {
            id: "hd800s",
            brand: "Sennheiser",
            model: "HD 800 S",
            form: HeadphoneForm::OpenBack,
            preamp_db: -6.0,
            bands: vec![ls(95.0, 5.2, 0.71), pk(1_900.0, 2.5, 1.4), pk(5_900.0, -4.8, 3.4), hs(10_500.0, -1.5, 0.71)],
        },
        HeadphonePreset {
            id: "focal-clear",
            brand: "Focal",
            model: "Clear",
            form: HeadphoneForm::OpenBack,
            preamp_db: -4.5,
            bands: vec![ls(75.0, 3.8, 0.71), pk(1_400.0, -1.4, 1.6), pk(5_800.0, -2.2, 3.0), hs(11_000.0, 1.2, 0.71)],
        },
        HeadphonePreset {
            id: "dt1990",
            brand: "Beyerdynamic",
            model: "DT 1990 Pro",
            form: HeadphoneForm::OpenBack,
            preamp_db: -4.0,
            bands: vec![ls(90.0, 3.2, 0.71), pk(2_200.0, 1.8, 1.6), pk(8_100.0, -6.5, 4.0), hs(12_000.0, -2.0, 0.71)],
        },
        HeadphonePreset {
            id: "sundara",
            brand: "HiFiMAN",
            model: "Sundara",
            form: HeadphoneForm::Planar,
            preamp_db: -5.5,
            bands: vec![ls(105.0, 5.0, 0.71), pk(2_000.0, 2.4, 1.8), pk(6_200.0, -2.8, 3.2), hs(10_000.0, -1.2, 0.71)],
        },
        HeadphonePreset {
            id: "arya-stealth",
            brand: "HiFiMAN",
            model: "Arya Stealth",
            form: HeadphoneForm::Planar,
            preamp_db: -4.5,
            bands: vec![ls(80.0, 4.0, 0.71), pk(1_850.0, 2.6, 1.8), pk(4_600.0, -2.4, 3.0), pk(7_800.0, -3.2, 3.8)],
        },
        HeadphonePreset {
            id: "lcd2c",
            brand: "Audeze",
            model: "LCD-2 Classic",
            form: HeadphoneForm::Planar,
            preamp_db: -7.0,
            bands: vec![ls(90.0, 3.8, 0.71), pk(1_000.0, -2.0, 1.2), pk(3_600.0, 6.2, 1.4), hs(9_000.0, 2.5, 0.71)],
        },
        HeadphonePreset {
            id: "dt770-80",
            brand: "Beyerdynamic",
            model: "DT 770 Pro 80Ω",
            form: HeadphoneForm::ClosedBack,
            preamp_db: -4.5,
            bands: vec![ls(70.0, 2.5, 0.71), pk(210.0, 2.8, 2.2), pk(3_900.0, 3.2, 2.4), pk(8_400.0, -5.2, 3.8)],
        },
        HeadphonePreset {
            id: "mdr-z1r",
            brand: "Sony",
            model: "MDR-Z1R",
            form: HeadphoneForm::ClosedBack,
            preamp_db: -5.0,
            bands: vec![ls(120.0, -3.2, 0.71), pk(3_100.0, 4.4, 1.6), pk(9_800.0, -4.5, 3.2), hs(13_000.0, -1.5, 0.71)],
        },
        HeadphonePreset {
            id: "blessing3",
            brand: "Moondrop",
            model: "Blessing 3",
            form: HeadphoneForm::Iem,
            preamp_db: -4.0,
            bands: vec![ls(105.0, 3.4, 0.71), pk(3_200.0, -1.6, 2.0), pk(6_500.0, -1.8, 3.0), hs(12_000.0, 1.5, 0.71)],
        },
        HeadphonePreset {
            id: "ie600",
            brand: "Sennheiser",
            model: "IE 600",
            form: HeadphoneForm::Iem,
            preamp_db: -3.5,
            bands: vec![ls(90.0, -1.5, 0.71), pk(2_600.0, 1.8, 1.8), pk(7_800.0, -3.8, 3.5), hs(12_500.0, -1.5, 0.71)],
        },
        HeadphonePreset {
            id: "airpods-max",
            brand: "Apple",
            model: "AirPods Max",
            form: HeadphoneForm::Wireless,
            preamp_db: -4.5,
            bands: vec![ls(110.0, -1.8, 0.71), pk(1_500.0, 1.6, 1.4), pk(4_200.0, 3.8, 2.0), hs(9_500.0, 1.8, 0.71)],
        },
        HeadphonePreset {
            id: "airpods-pro2",
            brand: "Apple",
            model: "AirPods Pro 2",
            form: HeadphoneForm::Wireless,
            preamp_db: -3.0,
            bands: vec![ls(95.0, -1.2, 0.71), pk(2_900.0, 2.0, 1.8), pk(6_200.0, -1.8, 2.6), hs(11_000.0, 1.6, 0.71)],
        },
        HeadphonePreset {
            id: "wh1000xm5",
            brand: "Sony",
            model: "WH-1000XM5",
            form: HeadphoneForm::Wireless,
            preamp_db: -5.5,
            bands: vec![ls(180.0, -4.8, 0.71), pk(2_700.0, 3.8, 1.5), pk(5_200.0, 2.4, 2.2), hs(9_000.0, 2.2, 0.71)],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::builtin_headphone_catalog;

    #[test]
    fn headphone_catalog_presets_have_safe_headroom_and_valid_bands() {
        let cat = builtin_headphone_catalog();
        assert!(cat.len() >= 14);
        for p in &cat {
            let cfg = p.to_dsp_config();
            assert!(cfg.preamp_db <= 0.0, "{} preamp should not be positive", p.id);
            assert!(!cfg.bands.is_empty());
            assert!(cfg.bands.iter().all(|b| b.freq_hz >= 20.0 && b.freq_hz <= 20_000.0));
        }
    }
}
