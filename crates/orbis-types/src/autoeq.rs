//! AutoEQ / EqualizerAPO ParametricEQ presets.

use crate::{DspConfig, MAX_PEQ_BANDS, PeqBand, PeqFilterKind};

/// Parses standard AutoEQ / EqualizerAPO ParametricEQ text into a safe `DspConfig`.
pub fn parse_autoeq_parametric(name: impl Into<String>, text: &str) -> DspConfig {
    let mut preamp_db = 0.0_f64;
    let mut bands = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Preamp:") {
            if let Some(tok) = rest.split_whitespace().next()
                && let Ok(val) = tok.parse::<f64>()
                && val.is_finite()
            {
                preamp_db = val.clamp(-24.0, 12.0);
            }
            continue;
        }
        if !trimmed.starts_with("Filter") || bands.len() >= MAX_PEQ_BANDS {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let enabled = tokens.iter().any(|t| t.eq_ignore_ascii_case("ON"));
        let kind = if tokens.iter().any(|t| matches!(t.to_ascii_uppercase().as_str(), "LS" | "LSC" | "LSQ")) {
            PeqFilterKind::LowShelf
        } else if tokens.iter().any(|t| matches!(t.to_ascii_uppercase().as_str(), "HS" | "HSC" | "HSQ")) {
            PeqFilterKind::HighShelf
        } else {
            PeqFilterKind::Peak
        };
        let mut freq_hz = None;
        let mut gain_db = None;
        let mut q = None;
        for w in tokens.windows(2) {
            match w[0] {
                "Fc" => freq_hz = w[1].parse::<f64>().ok(),
                "Gain" => gain_db = w[1].parse::<f64>().ok(),
                "Q" => q = w[1].parse::<f64>().ok(),
                _ => {}
            }
        }
        if let (Some(f), Some(g), Some(qv)) = (freq_hz, gain_db, q) {
            bands.push(PeqBand { freq_hz: f, gain_db: g, q: qv, enabled, kind }.clamped());
        }
    }
    DspConfig { preamp_db, bands, crossfeed_enabled: false, dither_24bit: true, preset_name: name.into(), ..Default::default() }
}
