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
    let root =
        std::env::temp_dir().join(format!("orbis-deck-t2-{tag}-{}-{seq}", std::process::id()));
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
    assert_eq!(
        manifest.overlay.as_ref().map(|o| o.kind),
        Some(OverlayKind::Dialog)
    );
    assert_eq!(manifest.palette.len(), 1);
    assert_eq!(manifest.capabilities.fs, Some(FsAccess::ReadOnly));

    let base = manifest.capability_digest();
    assert_eq!(base.len(), 64);
    assert_eq!(base, manifest.capability_digest());

    let mut net_diff = manifest.clone();
    net_diff.capabilities.net.push("genius.com".into());
    let mut fs_diff = manifest.clone();
    fs_diff.capabilities.fs = Some(FsAccess::ReadWrite);
    let mut exec_diff = manifest.clone();
    exec_diff.capabilities.exec.push("jq".into());
    let no_caps = ModManifest {
        name: "pure-ui".into(),
        capabilities: CapabilitySpec::default(),
        ..Default::default()
    };
    for other in [net_diff, fs_diff, exec_diff, no_caps] {
        assert_ne!(base, other.capability_digest());
    }

    let bad_dir = home.paths().mods.join("bad-mod");
    fs::create_dir_all(&bad_dir).unwrap();
    fs::write(bad_dir.join("mod.json"), r#"{"name":"../escape"}"#).unwrap();
    assert!(load_mod_manifest(&bad_dir).is_err());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn settings_file_preserves_prev_writes_error_clamps_zoom_and_migrates_legacy_themes() {
    let (root, home) = fresh_home("settings");
    let d = UserSettings::default();
    assert_eq!(
        (d.locale.as_str(), d.theme.as_str(), d.zoom),
        ("en", "studio-reference", 1.0)
    );

    let grant = CapabilityGrant {
        digest: "abc123".into(),
        granted: true,
    };
    let good_prev = UserSettings {
        zoom: 1.4,
        appearance: AppearanceMode::Dark,
        theme: "analog-vu-rack".into(),
        mods: ModOverrides {
            enable: vec!["status-bar".into()],
            disable: vec![],
        },
        ui_font: Some("Inter".into()),
        mono_font: Some("JetBrains Mono".into()),
        colors: BTreeMap::from([("accent".into(), "#f59e0b".into())]),
        show_menubar_marquee: false,
        capability_grants: BTreeMap::from([("lyrics-panel".into(), grant)]),
        ..UserSettings::default()
    };
    save_settings_atomic(&home, &good_prev).expect("save settings");

    for bad in ["{ invalid json !!!", r#"{"theme":"../outside"}"#] {
        fs::write(&home.paths().settings, bad).unwrap();
        assert_eq!(load_settings_or_last_good(&home, &good_prev), good_prev);
        assert!(root.join("settings.error").is_file());
    }

    fs::write(
        &home.paths().settings,
        r#"{"zoom":9.5,"theme":"retro-98","appearance":"light"}"#,
    )
    .unwrap();
    let updated = load_settings_or_last_good(&home, &good_prev);
    assert_eq!(updated.zoom, 2.5);
    assert_eq!(updated.theme, "retro-98");
    assert_eq!(updated.appearance, AppearanceMode::Light);
    assert!(!root.join("settings.error").exists());

    fs::write(&home.paths().settings, r#"{"zoom":0.1}"#).unwrap();
    assert_eq!(load_settings_or_last_good(&home, &good_prev).zoom, 0.5);

    for (legacy, target) in [
        ("ObsidianLavender", "studio-reference"),
        ("WarmAnalogAmber", "analog-vu-rack"),
        ("GraphiteStudio", "minimal-glass"),
        ("compact-bar", "minimal-glass"),
        ("MidnightCyan", "retro-98"),
        ("retro-rack", "retro-98"),
        ("unknown-legacy", "studio-reference"),
    ] {
        assert_eq!(migrate_legacy_theme_id(legacy), target);
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn keymap_enforces_scope_precedence_error_recovery_and_escape_hatches() {
    let (root, home) = fresh_home("keys");
    let mut fallback = KeymapConfig::new();
    let toggle = KeyBindingAction {
        command: "playback.toggle".into(),
        args: json!({}),
    };
    fallback.bind(KeyScope::Global, "space", toggle);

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

    let res = |c, m, p, t| resolve_key_action(&cfg, c, t, m, p).unwrap().command;
    assert_eq!(
        res("space", Some("lyrics-panel"), true, "retro-98"),
        "overlay.close"
    );
    assert_eq!(res("space", None, true, "retro-98"), "theme.reset");
    assert_eq!(
        res("space", None, true, "studio-reference"),
        "playback.play"
    );
    assert_eq!(
        res("space", None, false, "studio-reference"),
        "playback.toggle"
    );
    assert_eq!(
        res("cmd-shift-k", None, false, "studio-reference"),
        "app.palette"
    );

    for hatch in [
        "cmd-shift-r",
        "Shift+Cmd+R",
        "ctrl-alt-shift-escape",
        "Alt+Shift+Ctrl+Esc",
    ] {
        assert!(is_escape_hatch(hatch));
        let act = resolve_key_action(&cfg, hatch, "retro-98", Some("lyrics-panel"), true).unwrap();
        assert_eq!((act.command.as_str(), &act.args), ("app.reset", &json!({})));
    }
    assert!(!is_escape_hatch("cmd-r") && !is_escape_hatch("ctrl-"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn command_catalog_covers_spec_and_validates_args_strictly() {
    const REQUIRED: &str = "playback.play playback.pause playback.toggle playback.next playback.prev playback.seek playback.volume playback.mute queue.play_track queue.enqueue queue.orbit_radio dsp.apply_profile dsp.toggle_crossfeed theme.switch theme.clone theme.reset layout.toggle layout.show layout.hide layout.resize layout.select layout.clone layout.reset mod.enable mod.disable mod.open mod.clone mod.reload overlay.close window.reload app.settings app.palette app.reset app.zoom_in app.zoom_out app.zoom_reset";
    for name in REQUIRED.split_whitespace() {
        let d = COMMAND_CATALOG.iter().find(|c| c.name == name).unwrap();
        assert!(!d.group.is_empty() && !d.description.is_empty() && !d.args_schema.is_empty());
    }

    let ok = |c: &str, raw: &str| {
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert!(validate_command_call(c, &v).is_ok(), "{c} failed");
    };
    let err = |c: &str, raw: &str| {
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        assert!(validate_command_call(c, &v).is_err(), "{c} passed");
    };

    ok("playback.play", "{}");
    ok("playback.seek", r#"{"seconds":42.5}"#);
    ok("playback.volume", r#"{"volume":80}"#);
    ok("queue.enqueue", r#"{"track_id":"t1","position":"next"}"#);
    ok("queue.orbit_radio", r#"{"limit":20}"#);
    ok("theme.switch", r#"{"id":"retro-98"}"#);
    ok("layout.resize", r#"{"node_id":"sidebar","size":260}"#);
    ok("layout.select", r#"{"stack_id":"main","active":1}"#);
    ok(
        "mod.open",
        r#"{"name":"lyrics-panel","props":{"role":"dialog"}}"#,
    );

    err("nonexistent.cmd", "{}");
    err("playback.play", r#""not-an-object""#);
    err("playback.seek", r#"{"seconds":"forty"}"#);
    err("playback.seek", "{}");
    err("playback.volume", r#"{"volume":150}"#);
    err("playback.mute", r#"{"muted":"yes"}"#);
    err("queue.enqueue", r#"{"track_id":"t1","position":"top"}"#);
    err("queue.orbit_radio", r#"{"limit":999}"#);
    err("theme.switch", r#"{"id":"../evil"}"#);
    err("mod.open", r#"{"name":"lyrics-panel","props":123}"#);
}
