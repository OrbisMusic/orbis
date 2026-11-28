use orbis_deck::{OrbisHome, SharedStore, resolve_home_dir, resolve_home_dir_with, valid_slug};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_temp_root(tag: &str) -> PathBuf {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "orbis-deck-config-home-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn resolve_home_dir_respects_env_precedence() {
    let home = PathBuf::from("/Users/tester");

    let orbis_wins = resolve_home_dir_with(
        |k| match k {
            "ORBIS_HOME" => Some("/custom/orbis".into()),
            "XDG_CONFIG_HOME" => Some("/custom/xdg".into()),
            _ => None,
        },
        home.clone(),
    );
    assert_eq!(orbis_wins, PathBuf::from("/custom/orbis"));

    let xdg_wins = resolve_home_dir_with(
        |k| match k {
            "ORBIS_HOME" => Some("   ".into()),
            "XDG_CONFIG_HOME" => Some("/custom/xdg".into()),
            _ => None,
        },
        home.clone(),
    );
    assert_eq!(xdg_wins, PathBuf::from("/custom/xdg/orbis-music"));

    let fallback = resolve_home_dir_with(|_| None, home);
    assert_eq!(fallback, PathBuf::from("/Users/tester/.config/orbis-music"));
    assert!(!resolve_home_dir().as_os_str().is_empty());
}

#[test]
fn orbis_home_creates_layout_and_error_files_atomically() {
    let root = fresh_temp_root("home");
    let home = OrbisHome::open(root.clone()).expect("open home");
    let p = home.paths();

    assert_eq!(p.root, root);
    assert_eq!(p.settings, root.join("settings.json"));
    assert_eq!(p.keys, root.join("keys.json"));
    assert_eq!(p.shared, root.join("shared.json"));
    assert_eq!(p.installed, root.join("installed.json"));
    assert_eq!(p.agents_md, root.join("AGENTS.md"));
    assert_eq!(p.orbis_dts, root.join("orbis.d.ts"));
    assert_eq!(p.orbis_ui_dts, root.join("orbis-ui.d.ts"));
    assert_eq!(p.ui_sock, root.join("ui.sock"));
    assert!(p.layouts.is_dir());
    assert!(p.layout_state.is_dir());
    assert!(p.mods.is_dir());
    assert!(p.themes.is_dir());
    assert!(p.data.is_dir());
    assert!(p.fonts.is_dir());

    home.write_error_file("settings", "bad json on line 2");
    assert_eq!(
        fs::read_to_string(root.join("settings.error")).unwrap(),
        "bad json on line 2"
    );
    home.clear_error_file("settings");
    assert!(!root.join("settings.error").exists());
    home.clear_error_file("settings");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn shared_store_backs_up_corrupt_json_and_writes_atomically() {
    let root = fresh_temp_root("shared");
    let home = OrbisHome::open(root.clone()).expect("open home");
    let shared_path = &home.paths().shared;

    fs::write(shared_path, "{broken json!!!").unwrap();
    let mut store = SharedStore::load(shared_path);
    assert!(store.get("volume_boost").is_none());

    let backups: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("shared.json.corrupt-")
        })
        .collect();
    assert_eq!(backups.len(), 1, "expected exactly one corrupt backup");

    store
        .set_and_save("last_tab".into(), json!("lyrics"))
        .expect("save");
    let reloaded = SharedStore::load(shared_path);
    assert_eq!(reloaded.get("last_tab"), Some(&json!("lyrics")));

    let mod_data_path = home.paths().data.join("status-bar.json");
    let mut mod_store = SharedStore::load(&mod_data_path);
    mod_store
        .set_and_save("count".into(), json!(42))
        .expect("save mod data");
    assert_eq!(
        SharedStore::load(&mod_data_path).get("count"),
        Some(&json!(42))
    );

    let leftovers: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "temp files must be cleaned up");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn valid_slug_enforces_safe_ascii_identifiers() {
    assert!(valid_slug("studio-reference"));
    assert!(valid_slug("retro_98"));
    assert!(valid_slug(&"a".repeat(64)));

    assert!(!valid_slug(""));
    assert!(!valid_slug("../escape"));
    assert!(!valid_slug(".."));
    assert!(!valid_slug("a/b"));
    assert!(!valid_slug(r"a\b"));
    assert!(!valid_slug("with space"));
    assert!(!valid_slug("with.dot"));
    assert!(!valid_slug("null\0byte"));
    assert!(!valid_slug(&"a".repeat(65)));
}
