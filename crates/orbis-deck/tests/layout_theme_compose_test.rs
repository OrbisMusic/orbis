use orbis_deck::{
    AppearanceMode, BlockContent, ComposedWorkspace, FloatingEdge, LayoutClickState, LayoutNodeV2,
    LayoutTree, ModManifest, ModOverrides, ModPlace, NativeSlot, NodeSize, OrbisHome, OverlayKind,
    OverlaySpec, ResolvedTheme, SemanticColors, StackActive, TitlebarMode, UserSettings,
    resolve_workspace, save_layout_click_state,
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
        std::env::temp_dir().join(format!("orbis-deck-t3-{tag}-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    (root.clone(), OrbisHome::open(root).expect("open home"))
}

fn mod_entry(name: &str, place: ModPlace, overlay: Option<OverlayKind>) -> (String, ModManifest) {
    let ov = overlay.map(|kind| OverlaySpec {
        kind,
        width: None,
        height: None,
    });
    (
        name.into(),
        ModManifest {
            name: name.into(),
            place,
            overlay: ov,
            ..Default::default()
        },
    )
}

fn cfg(theme: &str) -> UserSettings {
    UserSettings {
        theme: theme.into(),
        ..Default::default()
    }
}

fn child(node: &LayoutNodeV2, idx: usize) -> &LayoutNodeV2 {
    match node {
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            &children[idx]
        }
        _ => panic!("expected container"),
    }
}

fn px_at(node: &LayoutNodeV2, idx: usize) -> Option<f32> {
    match child(node, idx).props().size {
        Some(NodeSize::Px { px }) => Some(px),
        _ => None,
    }
}

#[test]
fn adaptive_palette_switches_and_user_color_overrides_win() {
    let (root, home) = fresh_home("palette");
    let raw = r##"{"id":"adaptive-studio","name":"Adaptive","mode":"adaptive","palette":{"light":{"canvas":"#f8f7fc","accent":"#4f46e5"},"dark":{"canvas":"#0d0d12","accent":"#a78bfa"}},"typography":{"ui_font":"Inter","mono_font":"JetBrains Mono","base_size":14},"chrome":{"corner_radius":8,"border_width":1.5,"vibrancy_opacity":0.9,"window_blur":false}}"##;
    fs::write(home.paths().themes.join("adaptive-studio.json"), raw).unwrap();

    let mut s = cfg("adaptive-studio");
    let empty = BTreeMap::new();
    let dark = resolve_workspace(&home, &s, false, &empty, None);
    assert_eq!(dark.theme.colors.canvas, "#0d0d12");
    assert_eq!(dark.theme.colors.accent, "#a78bfa");
    assert_eq!(dark.theme.colors.ink, SemanticColors::default_dark().ink);

    let light = resolve_workspace(&home, &s, true, &empty, None);
    assert_eq!(light.theme.colors.canvas, "#f8f7fc");
    assert_eq!(light.theme.colors.accent, "#4f46e5");
    assert_eq!(light.theme.colors.ink, SemanticColors::default_light().ink);

    s.appearance = AppearanceMode::Dark;
    assert_eq!(
        resolve_workspace(&home, &s, true, &empty, None)
            .theme
            .colors
            .canvas,
        "#0d0d12"
    );

    s.appearance = AppearanceMode::Light;
    s.colors = BTreeMap::from([
        ("accent".into(), "#f59e0b".into()),
        ("danger".into(), "#ef4444".into()),
    ]);
    let over = resolve_workspace(&home, &s, false, &empty, None);
    assert_eq!(over.theme.colors.accent, "#f59e0b");
    assert_eq!(over.theme.colors.danger, "#ef4444");
    assert_eq!(over.theme.typography.ui_font.as_deref(), Some("Inter"));
    assert_eq!(over.theme.chrome.corner_radius, 8.0);
    assert_eq!(
        (NativeSlot::ALL.len(), SemanticColors::TOKENS.len()),
        (25, 33)
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn tristate_mods_takeover_suppression_and_slot_overrides_compose() {
    let (root, home) = fresh_home("compose");
    fs::write(home.paths().layouts.join("base-layout.json"), r#"{"id":"base-layout","name":"Base","titlebar":"none","traffic_lights":[12,14],"root":{"kind":"row","id":"root","children":[{"kind":"block","id":"left-bar","content":{"native":"sidebar"}},{"kind":"block","id":"main-stage","content":{"native":"stage"}}]}}"#).unwrap();
    let theme_base = r#"{"id":"normal-pack","name":"Normal","mode":"dark","takeover":false,"layout":"base-layout","mini_player":{"mod":"mini-viz","props":{"compact":true},"size":[360,96]},"mods":{"enable":["status-bar","lyrics-panel","custom-toast"],"disable":["eq-drawer"],"slot_overrides":{"left-bar":{"mod":"retro-nav","props":{"role":"nav"}}}}}"#;
    let theme_path = home.paths().themes.join("normal-pack.json");
    fs::write(&theme_path, theme_base).unwrap();

    let installed = BTreeMap::from([
        mod_entry("status-bar", ModPlace::Top, None),
        mod_entry("lyrics-panel", ModPlace::Right, None),
        mod_entry("eq-drawer", ModPlace::Bottom, None),
        mod_entry("custom-toast", ModPlace::Overlay, Some(OverlayKind::Toast)),
        mod_entry("retro-nav", ModPlace::None, None),
    ]);
    let mut settings = cfg("normal-pack");
    settings.mods = ModOverrides {
        enable: vec!["eq-drawer".into()],
        disable: vec!["lyrics-panel".into()],
    };

    let ws = resolve_workspace(&home, &settings, false, &installed, None);
    assert_eq!(ws.enabled_mods, ["status-bar", "custom-toast", "eq-drawer"]);
    assert_eq!(
        ws.auto_docked,
        [
            (ModPlace::Top, "status-bar".into()),
            (ModPlace::Bottom, "eq-drawer".into())
        ]
    );
    assert_eq!(ws.active_toast_mod.as_deref(), Some("custom-toast"));
    assert!(ws.has_stage_or_settings);
    assert_eq!(
        ws.theme.mini_player.as_ref().map(|m| &*m.mod_name),
        Some("mini-viz")
    );

    fs::write(&theme_path, theme_base.replace("false", "true")).unwrap();
    let tk = resolve_workspace(&home, &settings, false, &installed, None);
    assert!(tk.theme.takeover && tk.auto_docked.is_empty() && tk.active_toast_mod.is_none());
    let LayoutNodeV2::Block { content, .. } = child(&tk.layout.root, 0) else {
        panic!("block")
    };
    assert_eq!(
        *content,
        BlockContent::Mod {
            mod_name: "retro-nav".into(),
            props: json!({"role": "nav"})
        }
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn takeover_layout_without_stage_or_settings_flags_escape_safety() {
    let (root, home) = fresh_home("stage-flag");
    fs::write(home.paths().themes.join("retro-98.json"), r#"{"id":"retro-98","name":"Retro 98","takeover":true,"layout":{"id":"retro-98","name":"Retro 98","titlebar":"none","toast_mod":"win98-toast","root":{"kind":"block","id":"desktop","content":{"mod":"retro-98","props":{"role":"desktop"}}}}}"#).unwrap();
    let ws = resolve_workspace(&home, &cfg("retro-98"), false, &BTreeMap::new(), None);
    assert!(!ws.has_stage_or_settings);
    assert_eq!(ws.active_toast_mod.as_deref(), Some("win98-toast"));
    assert_eq!(ws.layout.titlebar, TitlebarMode::None);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn click_state_merges_when_hash_matches_and_yields_on_file_edit() {
    let (root, home) = fresh_home("click-state");
    let raw = r#"{"id":"studio-clicks","name":"Studio Clicks","root":{"kind":"row","id":"root","children":[{"kind":"block","id":"sidebar","size":{"px":240},"content":{"native":"sidebar"}},{"kind":"stack","id":"tabs","active":0,"children":[{"kind":"block","id":"home","content":{"native":"home"}},{"kind":"block","id":"stage","content":{"native":"stage"}}]}]},"floating":[{"id":"mini-viz","content":{"native":"spectrum"},"edge":"bottom","align":"end","peek":28}]}"#;
    let layout_path = home.paths().layouts.join("studio-clicks.json");
    fs::write(&layout_path, raw).unwrap();
    let hash = blake3::hash(raw.as_bytes()).to_hex().to_string();
    let clicks_json = format!(
        r#"{{"source_hash":"{hash}","sizes":{{"sidebar":310}},"hidden":{{"home":true}},"stack_active":{{"tabs":1}},"floating_positions":{{"mini-viz":{{"edge":"top","align":"start","offset":12}}}}}}"#
    );
    let clicks: LayoutClickState = serde_json::from_str(&clicks_json).unwrap();
    save_layout_click_state(&home, "studio-clicks", &clicks).expect("save clicks");
    let tp = home.paths().themes.join("t.json");
    fs::write(tp, r#"{"id":"t","name":"T","layout":"studio-clicks"}"#).unwrap();
    let s = cfg("t");
    let empty = BTreeMap::new();

    let merged = resolve_workspace(&home, &s, false, &empty, None);
    assert_eq!(px_at(&merged.layout.root, 0), Some(310.0));
    let LayoutNodeV2::Stack {
        active, children, ..
    } = child(&merged.layout.root, 1)
    else {
        panic!("stack")
    };
    assert_eq!(*active, Some(StackActive::Index(1)));
    assert!(children[0].props().hidden && merged.layout.floating[0].edge == FloatingEdge::Top);

    let mut edited: LayoutTree = serde_json::from_str(raw).unwrap();
    if let LayoutNodeV2::Row {
        ref mut children, ..
    } = edited.root
    {
        children[0].props_mut().size = Some(NodeSize::Px { px: 280.0 });
    }
    fs::write(&layout_path, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
    let after = resolve_workspace(&home, &s, false, &empty, None);
    assert_eq!(px_at(&after.layout.root, 0), Some(280.0));
    assert_eq!(after.layout.floating[0].edge, FloatingEdge::Bottom);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn invalid_theme_or_layout_falls_back_to_prev_and_writes_error_files() {
    let (root, home) = fresh_home("errors");
    let lp = home.paths().layouts.join("good-layout.json");
    let tp = home.paths().themes.join("good-theme.json");
    fs::write(&lp, r#"{"id":"good-layout","name":"Good","root":{"kind":"block","id":"s","content":{"native":"stage"}}}"#).unwrap();
    fs::write(&tp, r##"{"id":"good-theme","name":"Good","layout":"good-layout","palette":{"accent":"#22d3ee"}}"##).unwrap();
    let s = cfg("good-theme");
    let empty = BTreeMap::new();

    let prev: ComposedWorkspace = resolve_workspace(&home, &s, false, &empty, None);
    assert_eq!(prev.theme.colors.accent, "#22d3ee");

    fs::write(&tp, "{ invalid theme json").unwrap();
    let r1 = resolve_workspace(&home, &s, false, &empty, Some(&prev));
    assert_eq!(r1.theme.colors.accent, "#22d3ee");
    assert!(home.paths().themes.join("good-theme.error").is_file());

    fs::write(&tp, r##"{"id":"good-theme","name":"Good","layout":"good-layout","palette":{"accent":"#38bdf8"}}"##).unwrap();
    fs::write(&lp, "{ broken layout json").unwrap();
    let r2 = resolve_workspace(&home, &s, false, &empty, Some(&prev));
    assert_eq!(r2, prev);
    assert!(!home.paths().themes.join("good-theme.error").exists());
    assert!(home.paths().layouts.join("good-layout.error").is_file());

    fs::write(&lp, r#"{"id":"good-layout","name":"Good","root":{"kind":"block","id":"s","content":{"native":"settings"}}}"#).unwrap();
    let fixed = resolve_workspace(&home, &s, false, &empty, Some(&prev));
    assert_eq!(fixed.theme.colors.accent, "#38bdf8");
    assert!(!home.paths().layouts.join("good-layout.error").exists());
    let _: Option<ResolvedTheme> = Some(fixed.theme);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn theme_widgets_skin_parses() {
    let pack: orbis_deck::ThemePack = serde_json::from_str(r#"{"id":"wood","name":"Wood","widgets":{"skin":"analog"}}"#).unwrap();
    assert_eq!(pack.widgets.skin.as_deref(), Some("analog"));
    let plain: orbis_deck::ThemePack = serde_json::from_str(r#"{"id":"plain","name":"Plain"}"#).unwrap();
    assert_eq!(plain.widgets.skin, None);
}
