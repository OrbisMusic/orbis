use super::*;
use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn english_base_fallback_and_translations_work() {
    assert_eq!(t(LocaleId::En, "topbar.title"), "Listening Room");
    assert_ne!(t(LocaleId::Vi, "topbar.title"), "Listening Room");
    assert_ne!(t(LocaleId::Ja, "topbar.title"), "Listening Room");
    assert_eq!(t(LocaleId::Vi, "missing.fallback.key"), "missing.fallback.key");
    assert_eq!(tf(LocaleId::En, "shelf.albums_count", &[("n", "72")]), "72 albums");
    assert_eq!(tier_badge(LocaleId::En, IntegrityTier::LossyDecoded), "STANDARD");
    assert_ne!(tier_badge(LocaleId::Vi, IntegrityTier::LossyDecoded), "STANDARD");
    assert_ne!(tier_badge(LocaleId::Ja, IntegrityTier::LossyDecoded), "STANDARD");
    assert_ne!(tier_subtitle(LocaleId::Ja, IntegrityTier::LossyDecoded), "Perceptual Lossy Source");
    assert_ne!(localize_dsp_preset(LocaleId::Ja, "Bypass (Bit-Exact)"), "Bypass (Bit-Exact)");
}

fn count_json_key_lines(raw: &str) -> usize {
    raw.lines().filter(|l| l.trim_start().starts_with('"') && l.contains("\":")).count()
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
    let en_raw = include_str!("../locales/en.json");
    let vi_raw = include_str!("../locales/vi.json");
    let ja_raw = include_str!("../locales/ja.json");
    let en: Dict = serde_json::from_str(en_raw).expect("en.json");
    let vi: Dict = serde_json::from_str(vi_raw).expect("vi.json");
    let ja: Dict = serde_json::from_str(ja_raw).expect("ja.json");
    assert_eq!(count_json_key_lines(en_raw), en.len(), "en.json has duplicate keys");
    assert_eq!(count_json_key_lines(vi_raw), vi.len(), "vi.json has duplicate keys");
    assert_eq!(count_json_key_lines(ja_raw), ja.len(), "ja.json has duplicate keys");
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

#[test]
fn seed_and_discover_locales_preserve_user_edits_and_find_custom_files() {
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("orbis-i18n-test-{ts}"));
    seed_locales(&dir);
    assert!(dir.join("en.json").exists());
    assert!(dir.join("vi.json").exists());
    assert!(dir.join("ja.json").exists());

    // User customization is preserved across subsequent seeds.
    std::fs::write(dir.join("vi.json"), r#"{"topbar.title":"Custom"}"#).expect("write override");
    std::fs::write(dir.join("fr.json"), r#"{"locale.name":"Français"}"#).expect("write fr");
    std::fs::write(dir.join("ko.json"), r#"{"locale.name":"한국어"}"#).expect("write ko");
    std::fs::write(dir.join("invalid name.json"), "{}").expect("write invalid");
    seed_locales(&dir);
    assert_eq!(std::fs::read_to_string(dir.join("vi.json")).expect("read vi"), r#"{"topbar.title":"Custom"}"#);

    let found = discover_locales_in(&dir);
    assert_eq!(found, vec![LocaleId::En, LocaleId::Vi, LocaleId::Ja, LocaleId::from_code("fr"), LocaleId::from_code("ko")]);
    let _ = std::fs::remove_dir_all(&dir);
}
