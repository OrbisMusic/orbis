use orbis_db::OrbisStore;
use orbis_types::{LocaleId, RepeatMode};
use std::collections::HashMap;
use std::sync::OnceLock;

type Dict = HashMap<String, String>;

fn load_bundle(code: &str, embedded: &str) -> Dict {
    let mut map: Dict = serde_json::from_str(embedded).unwrap_or_default();
    let custom = OrbisStore::app_support_dir().join("locales").join(format!("{code}.json"));
    if let Ok(raw) = std::fs::read_to_string(custom)
        && let Ok(overrides) = serde_json::from_str::<Dict>(&raw)
    {
        map.extend(overrides);
    }
    map
}

fn en_dict() -> &'static Dict {
    static EN: OnceLock<Dict> = OnceLock::new();
    EN.get_or_init(|| load_bundle("en", include_str!("../locales/en.json")))
}

fn dict_for(locale: LocaleId) -> &'static Dict {
    static VI: OnceLock<Dict> = OnceLock::new();
    static JA: OnceLock<Dict> = OnceLock::new();
    match locale {
        LocaleId::En => en_dict(),
        LocaleId::Vi => VI.get_or_init(|| load_bundle("vi", include_str!("../locales/vi.json"))),
        LocaleId::Ja => JA.get_or_init(|| load_bundle("ja", include_str!("../locales/ja.json"))),
    }
}

pub fn t(locale: LocaleId, key: &'static str) -> &'static str {
    dict_for(locale)
        .get(key)
        .or_else(|| en_dict().get(key))
        .map(String::as_str)
        .unwrap_or(key)
}

pub fn tf(locale: LocaleId, key: &'static str, vars: &[(&str, &str)]) -> String {
    let mut out = t(locale, key).to_string();
    for (name, val) in vars {
        out = out.replace(&format!("{{{name}}}"), val);
    }
    out
}

pub fn locale_name(locale: LocaleId) -> &'static str {
    t(locale, "locale.name")
}

pub fn repeat_toast(locale: LocaleId, mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Off => t(locale, "toast.repeat_off"),
        RepeatMode::Queue => t(locale, "toast.repeat_queue"),
        RepeatMode::One => t(locale, "toast.repeat_one"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn english_base_fallback_and_translations_work() {
        assert_eq!(t(LocaleId::En, "topbar.title"), "Listening Room");
        assert_ne!(t(LocaleId::Vi, "topbar.title"), "Listening Room");
        assert_ne!(t(LocaleId::Ja, "topbar.title"), "Listening Room");
        assert_eq!(t(LocaleId::Vi, "missing.fallback.key"), "missing.fallback.key");
        assert_eq!(tf(LocaleId::En, "shelf.albums_count", &[("n", "72")]), "72 albums");
    }

    fn extract_placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{'
                && let Some(rel) = s[i + 1..].find('}')
            {
                let name = &s[i + 1..i + 1 + rel];
                if !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    out.insert(name.to_string());
                }
                i += rel + 2;
                continue;
            }
            i += 1;
        }
        out
    }

    #[test]
    fn all_embedded_locales_have_exact_key_parity_with_english() {
        let en: Dict = serde_json::from_str(include_str!("../locales/en.json")).expect("en.json");
        let vi: Dict = serde_json::from_str(include_str!("../locales/vi.json")).expect("vi.json");
        let ja: Dict = serde_json::from_str(include_str!("../locales/ja.json")).expect("ja.json");
        let en_keys: BTreeSet<&str> = en.keys().map(String::as_str).collect();
        let vi_keys: BTreeSet<&str> = vi.keys().map(String::as_str).collect();
        let ja_keys: BTreeSet<&str> = ja.keys().map(String::as_str).collect();
        assert_eq!(en_keys, vi_keys, "vi.json key mismatch vs en.json");
        assert_eq!(en_keys, ja_keys, "ja.json key mismatch vs en.json");
        for (key, en_val) in &en {
            let expected = extract_placeholders(en_val);
            assert_eq!(extract_placeholders(&vi[key]), expected, "vi.json placeholder mismatch for {key}");
            assert_eq!(extract_placeholders(&ja[key]), expected, "ja.json placeholder mismatch for {key}");
            assert!(!vi[key].trim().is_empty(), "vi.json empty value for {key}");
            assert!(!ja[key].trim().is_empty(), "ja.json empty value for {key}");
        }
    }
}
