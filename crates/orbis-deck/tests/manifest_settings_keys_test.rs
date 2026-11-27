use orbis_deck::{
    AppearanceMode, COMMAND_CATALOG, CapabilityGrant, CapabilitySpec, FsAccess, KeyBindingAction,
    KeyScope, KeymapConfig, ModManifest, ModOverrides, ModPlace, OrbisHome, OverlayKind,
    UserSettings, is_escape_hatch, load_keymap_or_last_good, load_mod_manifest,
    load_settings_or_last_good, migrate_legacy_theme_id, resolve_key_action, save_settings_atomic,
    validate_command_call,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbis-deck-t2-{tag}-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).expect("open home");
    (root, home)
}

#[test]
fn mod_manifest_loads_and_capability_digest_tracks_all_fields() {
    let (root, home) = fresh_home("manifest");
    let mod_dir = home.paths().mods.join("lyrics-panel");
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("mod.json"),
        r#"{
          "name": "lyrics-panel", "title": "Lyrics Panel", "version": "1.0.0",
          "description": "Synced lyrics viewer", "place": "right", "size": 320, "focusable": true,
          "overlay": { "kind": "dialog", "width": 520, "height": 420 },
          "palette": [{ "title": "Toggle Lyrics", "command": "mod.open", "args": { "name": "lyrics-panel" } }],
          "capabilities": { "net": ["lrclib.net"], "fs": "read_only", "exec": ["curl"] }
        }"#,
    )
    .unwrap();

    let manifest = load_mod_manifest(&mod_dir).expect("load valid manifest");
    assert_eq!(manifest.name, "lyrics-panel");
    assert_eq!(manifest.place, ModPlace::Right);
    assert_eq!(manifest.size, Some(320.0));
    assert!(manifest.focusable);
    assert_eq!(manifest.overlay.as_ref().map(|o| o.kind), Some(OverlayKind::Dialog));
    assert_eq!(manifest.palette.len(), 1);
    assert_eq!(manifest.capabilities.fs, Some(FsAccess::ReadOnly));

    let base_digest = manifest.capability_digest();
    assert_eq!(base_digest.len(), 64);
    assert_eq!(base_digest, manifest.capability_digest());

    let mut net_changed = manifest.clone();
    net_changed.capabilities.net.push("genius.com".into());
    assert_ne!(base_digest, net_changed.capability_digest());

    let mut fs_changed = manifest.clone();
    fs_changed.capabilities.fs = Some(FsAccess::ReadWrite);
    assert_ne!(base_digest, fs_changed.capability_digest());

    let mut exec_changed = manifest.clone();
    exec_changed.capabilities.exec.push("jq".into());
    assert_ne!(base_digest, exec_changed.capability_digest());

    let no_caps = ModManifest { name: "pure-ui".into(), capabilities: CapabilitySpec::default(), ..Default::default() };
    assert_ne!(base_digest, no_caps.capability_digest());

    let bad_dir = home.paths().mods.join("bad-mod");
    fs::create_dir_all(&bad_dir).unwrap();
    fs::write(bad_dir.join("mod.json"), r#"{"name":"../escape"}"#).unwrap();
    assert!(load_mod_manifest(&bad_dir).is_err());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn settings_file_preserves_prev_writes_error_clamps_zoom_and_migrates_legacy_themes() {
    let (root, home) = fresh_home("settings");
    let defaults = UserSettings::default();
    assert_eq!(defaults.locale, "en");
    assert_eq!(defaults.theme, "studio-reference");
    assert_eq!(defaults.zoom, 1.0);

    let good_prev = UserSettings {
        zoom: 1.4,
        appearance: AppearanceMode::Dark,
        theme: "analog-vu-rack".into(),
        mods: ModOverrides { enable: vec!["status-bar".into()], disable: vec![] },
        ui_font: Some("Inter".into()),
        mono_font: Some("JetBrains Mono".into()),
        colors: BTreeMap::from([("accent".into(), "#f59e0b".into())]),
        locale: "en".into(),
        show_menubar_marquee: false,
        capability_grants: BTreeMap::from([(
            "lyrics-panel".into(),
            CapabilityGrant { digest: "abc123".into(), granted: true },
        )]),
    };
    save_settings_atomic(&home, &good_prev).expect("save settings");

    fs::write(&home.paths().settings, "{ invalid json !!!").unwrap();
    assert_eq!(load_settings_or_last_good(&home, &good_prev), good_prev);
    assert!(root.join("settings.error").is_file());

    fs::write(&home.paths().settings, r#"{"theme":"../outside"}"#).unwrap();
    assert_eq!(load_settings_or_last_good(&home, &good_prev), good_prev);
    assert!(root.join("settings.error").is_file());

    fs::write(&home.paths().settings, r#"{"zoom":9.5,"theme":"retro-98","appearance":"light"}"#).unwrap();
    let updated = load_settings_or_last_good(&home, &good_prev);
    assert_eq!(updated.zoom, 2.5);
    assert_eq!(updated.theme, "retro-98");
    assert_eq!(updated.appearance, AppearanceMode::Light);
    assert!(!root.join("settings.error").exists());

    fs::write(&home.paths().settings, r#"{"zoom":0.1}"#).unwrap();
    assert_eq!(load_settings_or_last_good(&home, &good_prev).zoom, 0.5);

    assert_eq!(migrate_legacy_theme_id("ObsidianLavender"), "studio-reference");
    assert_eq!(migrate_legacy_theme_id("WarmAnalogAmber"), "analog-vu-rack");
    assert_eq!(migrate_legacy_theme_id("GraphiteStudio"), "minimal-glass");
    assert_eq!(migrate_legacy_theme_id("compact-bar"), "minimal-glass");
    assert_eq!(migrate_legacy_theme_id("MidnightCyan"), "retro-98");
    assert_eq!(migrate_legacy_theme_id("retro-rack"), "retro-98");
    assert_eq!(migrate_legacy_theme_id("unknown-legacy"), "studio-reference");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn keymap_enforces_scope_precedence_error_recovery_and_escape_hatches() {
    let (root, home) = fresh_home("keys");
    let mut fallback = KeymapConfig::new();
    fallback.bind(KeyScope::Global, "space", KeyBindingAction { command: "playback.toggle".into(), args: json!({}) });

    fs::write(&home.paths().keys, "{ broken json").unwrap();
    assert_eq!(load_keymap_or_last_good(&home, &fallback), fallback);
    assert!(root.join("keys.error").is_file());

    fs::write(
        &home.paths().keys,
        r#"{
          "global": { "space": "playback.toggle", "Shift+Cmd+K": "app.palette", "cmd-shift-r": "playback.pause", "ctrl-alt-shift-escape": "playback.play" },
          "player": { "space": { "command": "playback.play", "args": {} } },
          "theme:retro-98": { "space": "theme.reset" },
          "mod:lyrics-panel": { "space": "overlay.close", "cmd-shift-r": "mod.reload" }
        }"#,
    )
    .unwrap();

    let cfg = load_keymap_or_last_good(&home, &fallback);
    assert!(!root.join("keys.error").exists());

    assert_eq!(resolve_key_action(&cfg, "space", "retro-98", Some("lyrics-panel"), true).unwrap().command, "overlay.close");
    assert_eq!(resolve_key_action(&cfg, "space", "retro-98", None, true).unwrap().command, "theme.reset");
    assert_eq!(resolve_key_action(&cfg, "space", "studio-reference", None, true).unwrap().command, "playback.play");
    assert_eq!(resolve_key_action(&cfg, "space", "studio-reference", None, false).unwrap().command, "playback.toggle");
    assert_eq!(resolve_key_action(&cfg, "cmd-shift-k", "studio-reference", None, false).unwrap().command, "app.palette");

    assert!(is_escape_hatch("cmd-shift-r"));
    assert!(is_escape_hatch("Shift+Cmd+R"));
    assert!(is_escape_hatch("ctrl-alt-shift-escape"));
    assert!(is_escape_hatch("Alt+Shift+Ctrl+Esc"));
    assert!(!is_escape_hatch("cmd-r"));
    assert!(!is_escape_hatch("ctrl-"));

    for chord in ["cmd-shift-r", "Shift+Cmd+R", "ctrl-alt-shift-escape", "CTRL-SHIFT-ALT-ESC"] {
        let action = resolve_key_action(&cfg, chord, "retro-98", Some("lyrics-panel"), true).expect("escape hatch");
        assert_eq!(action.command, "app.reset");
        assert_eq!(action.args, json!({}));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn command_catalog_covers_spec_and_validates_args_strictly() {
    let required = [
        "playback.play", "playback.pause", "playback.toggle", "playback.next", "playback.prev",
        "playback.seek", "playback.volume", "playback.mute",
        "queue.play_track", "queue.enqueue", "queue.orbit_radio",
        "dsp.apply_profile", "dsp.toggle_crossfeed",
        "theme.switch", "theme.clone", "theme.reset",
        "layout.toggle", "layout.show", "layout.hide", "layout.resize", "layout.select", "layout.clone", "layout.reset",
        "mod.enable", "mod.disable", "mod.open", "mod.clone", "mod.reload",
        "overlay.close", "window.reload",
        "app.settings", "app.palette", "app.reset", "app.zoom_in", "app.zoom_out", "app.zoom_reset",
    ];
    for name in required {
        let desc = COMMAND_CATALOG.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("missing {name}"));
        assert!(!desc.group.is_empty() && !desc.description.is_empty() && !desc.args_schema.is_empty());
    }

    assert!(validate_command_call("playback.play", &json!({})).is_ok());
    assert!(validate_command_call("playback.seek", &json!({ "seconds": 42.5 })).is_ok());
    assert!(validate_command_call("playback.volume", &json!({ "volume": 80 })).is_ok());
    assert!(validate_command_call("queue.enqueue", &json!({ "track_id": "t1", "position": "next" })).is_ok());
    assert!(validate_command_call("queue.orbit_radio", &json!({ "limit": 20 })).is_ok());
    assert!(validate_command_call("theme.switch", &json!({ "id": "retro-98" })).is_ok());
    assert!(validate_command_call("layout.resize", &json!({ "node_id": "sidebar", "size": 260 })).is_ok());
    assert!(validate_command_call("layout.select", &json!({ "stack_id": "main", "active": 1 })).is_ok());
    assert!(validate_command_call("mod.open", &json!({ "name": "lyrics-panel", "props": { "role": "dialog" } })).is_ok());

    assert!(validate_command_call("nonexistent.cmd", &json!({})).is_err());
    assert!(validate_command_call("playback.play", &json!("not-an-object")).is_err());
    assert!(validate_command_call("playback.seek", &json!({ "seconds": "forty" })).is_err());
    assert!(validate_command_call("playback.seek", &json!({})).is_err());
    assert!(validate_command_call("playback.volume", &json!({ "volume": 150 })).is_err());
    assert!(validate_command_call("playback.mute", &json!({ "muted": "yes" })).is_err());
    assert!(validate_command_call("queue.enqueue", &json!({ "track_id": "t1", "position": "top" })).is_err());
    assert!(validate_command_call("queue.orbit_radio", &json!({ "limit": 999 })).is_err());
    assert!(validate_command_call("theme.switch", &json!({ "id": "../evil" })).is_err());
    assert!(validate_command_call("mod.open", &json!({ "name": "lyrics-panel", "props": 123 })).is_err());
}
