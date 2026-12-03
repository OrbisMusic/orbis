use orbis_types::{IntegrityTier, LocaleId, RepeatMode};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{OnceLock, RwLock};

type Dict = HashMap<String, String>;

const EN_JSON: &str = include_str!("../locales/en.json");
const VI_JSON: &str = include_str!("../locales/vi.json");
const JA_JSON: &str = include_str!("../locales/ja.json");

/// Seeds built-in locale files into `dir` when missing, preserving existing user edits.
pub fn seed_locales(dir: &Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    for (code, raw) in [("en", EN_JSON), ("vi", VI_JSON), ("ja", JA_JSON)] {
        let path = dir.join(format!("{code}.json"));
        if !path.exists() {
            let _ = std::fs::write(path, raw);
        }
    }
}

fn is_valid_locale_stem(stem: &str) -> bool {
    !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub(crate) fn discover_locales_in(dir: &Path) -> Vec<LocaleId> {
    let mut out = LocaleId::BUILTIN.to_vec();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut extras: Vec<LocaleId> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("json") {
                return None;
            }
            let stem = path.file_stem()?.to_str()?;
            is_valid_locale_stem(stem).then(|| LocaleId::from_code(stem))
        })
        .filter(|loc| !out.contains(loc))
        .collect();
    extras.sort_by_key(|loc| loc.code());
    extras.dedup();
    out.extend(extras);
    out
}

pub fn available_locales() -> &'static [LocaleId] {
    static LOCALES: OnceLock<Vec<LocaleId>> = OnceLock::new();
    LOCALES.get_or_init(|| discover_locales_in(&orbis_types::OrbisPaths::current().locales))
}

pub fn next_locale(current: LocaleId) -> LocaleId {
    let all = available_locales();
    let idx = all.iter().position(|&l| l == current).unwrap_or(0);
    all[(idx + 1) % all.len()]
}

fn load_bundle(code: &str, embedded: &str) -> Dict {
    let mut map: Dict = serde_json::from_str(embedded).unwrap_or_default();
    let custom = orbis_types::OrbisPaths::current().locales.join(format!("{code}.json"));
    if let Ok(raw) = std::fs::read_to_string(custom)
        && let Ok(overrides) = serde_json::from_str::<Dict>(&raw)
    {
        map.extend(overrides);
    }
    map
}

fn en_dict() -> &'static Dict {
    static EN: OnceLock<Dict> = OnceLock::new();
    EN.get_or_init(|| load_bundle("en", EN_JSON))
}

fn dict_for(locale: LocaleId) -> &'static Dict {
    static VI: OnceLock<Dict> = OnceLock::new();
    static JA: OnceLock<Dict> = OnceLock::new();
    static CUSTOM: OnceLock<RwLock<HashMap<&'static str, &'static Dict>>> = OnceLock::new();
    match locale.code() {
        "en" => en_dict(),
        "vi" => VI.get_or_init(|| load_bundle("vi", VI_JSON)),
        "ja" => JA.get_or_init(|| load_bundle("ja", JA_JSON)),
        code => {
            let cache = CUSTOM.get_or_init(Default::default);
            if let Some(&dict) = cache.read().unwrap_or_else(std::sync::PoisonError::into_inner).get(code) {
                return dict;
            }
            let mut map = cache.write().unwrap_or_else(std::sync::PoisonError::into_inner);
            *map.entry(code).or_insert_with(|| Box::leak(Box::new(load_bundle(code, "{}"))))
        }
    }
}

pub fn t(locale: LocaleId, key: &'static str) -> &'static str {
    dict_for(locale).get(key).or_else(|| en_dict().get(key)).map(String::as_str).unwrap_or(key)
}

pub fn tf(locale: LocaleId, key: &'static str, vars: &[(&str, &str)]) -> String {
    let mut out = t(locale, key).to_string();
    for (name, val) in vars {
        out = out.replace(&format!("{{{name}}}"), val);
    }
    out
}

/// Built-in queue source names are stored in English (also the orbis-db default); user names pass through.
pub fn localize_queue_source(locale: LocaleId, source: &str) -> &str {
    match source {
        "Your Shelf" => t(locale, "shelf.title"),
        "Up Next" => t(locale, "upnext.title"),
        "Orbit Radio" => t(locale, "queue.radio_title"),
        _ => source,
    }
}

pub fn locale_name(locale: LocaleId) -> &'static str {
    dict_for(locale).get("locale.name").map(String::as_str).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| locale.code())
}

pub fn repeat_toast(locale: LocaleId, mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Off => t(locale, "toast.repeat_off"),
        RepeatMode::Queue => t(locale, "toast.repeat_queue"),
        RepeatMode::One => t(locale, "toast.repeat_one"),
    }
}

pub fn tier_badge(locale: LocaleId, tier: IntegrityTier) -> &'static str {
    match tier {
        IntegrityTier::BitPerfect => t(locale, "signal.tier.bit_perfect"),
        IntegrityTier::StudioDsp64 => t(locale, "signal.tier.studio_dsp64"),
        IntegrityTier::SystemResampled => t(locale, "signal.tier.system_resampled"),
        IntegrityTier::LossyDecoded => t(locale, "signal.tier.lossy"),
    }
}

pub fn tier_subtitle(locale: LocaleId, tier: IntegrityTier) -> &'static str {
    match tier {
        IntegrityTier::BitPerfect => t(locale, "signal.sub.bit_perfect"),
        IntegrityTier::StudioDsp64 => t(locale, "signal.sub.studio_dsp64"),
        IntegrityTier::SystemResampled => t(locale, "signal.sub.system_resampled"),
        IntegrityTier::LossyDecoded => t(locale, "signal.sub.lossy"),
    }
}

pub fn localize_dsp_preset(locale: LocaleId, name: &str) -> &str {
    match name {
        "Bypass (Bit-Exact)" => t(locale, "signal.preset_bypass"),
        "Late Night Warmth + Crossfeed" => t(locale, "signal.preset_warm"),
        "Reference Headphone Target" => t(locale, "signal.preset_ref"),
        "Custom Matrix" => t(locale, "signal.preset_custom"),
        other => other,
    }
}

#[cfg(test)]
#[path = "i18n_tests.rs"]
mod tests;
