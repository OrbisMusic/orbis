use orbis_db::OrbisStore;
use orbis_types::LocaleId;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_base_fallback_and_translations_work() {
        assert_eq!(t(LocaleId::En, "topbar.title"), "Listening Room");
        assert_ne!(t(LocaleId::Vi, "topbar.title"), "Listening Room");
        assert_ne!(t(LocaleId::Ja, "topbar.title"), "Listening Room");
        assert_eq!(t(LocaleId::Vi, "missing.fallback.key"), "missing.fallback.key");
        assert_eq!(tf(LocaleId::En, "shelf.albums_count", &[("n", "72")]), "72 albums");
    }
}
