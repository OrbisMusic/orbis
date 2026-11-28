use orbis_deck::{
    ComposedWorkspace, LayoutTree, MiniPlayerOverride, NativeSlot, NodeSize, OrbisHome,
    load_layout_click_state,
};
use orbis_ui::mini_player::{MINI_HEIGHT, MINI_WIDTH, MiniView, resolve_mini_view};
use orbis_ui::native_slots::{SlotSurface, classify_slot};
use orbis_ui::shell_host::{clamp_divider, persist_divider_size, settings_as_modal};
use orbis_ui::shell_state::mount_specs;
use orbis_ui::state::ActiveNav;
use serde_json::json;

#[test]
fn all_25_native_slots_map_to_a_renderer_surface() {
    assert_eq!(NativeSlot::ALL.len(), 25);
    for slot in NativeSlot::ALL {
        let name = serde_json::to_value(slot).unwrap();
        assert_eq!(name, json!(slot.as_str()));
        let _ = classify_slot(*slot);
    }
    assert_eq!(classify_slot(NativeSlot::Titlebar), SlotSurface::Overlay);
    assert_eq!(classify_slot(NativeSlot::Sidebar), SlotSurface::Chrome);
    assert_eq!(classify_slot(NativeSlot::PlayerBar), SlotSurface::Chrome);
    assert_eq!(classify_slot(NativeSlot::Stage), SlotSurface::Stage);
    assert_eq!(
        classify_slot(NativeSlot::Tracks),
        SlotSurface::Page(ActiveNav::Tracks)
    );
    assert_eq!(
        classify_slot(NativeSlot::Settings),
        SlotSurface::Page(ActiveNav::Settings)
    );
    assert_eq!(classify_slot(NativeSlot::VuRack), SlotSurface::Widget);
    assert_eq!(classify_slot(NativeSlot::Empty), SlotSurface::Empty);
}

fn takeover_layout() -> LayoutTree {
    serde_json::from_value(json!({
        "id": "retro",
        "titlebar": "none",
        "root": { "kind": "column", "children": [
            { "kind": "block", "id": "desk", "content": { "mod": "retro-98" } },
            { "kind": "block", "id": "tracks", "content": { "native": "tracks" } }
        ]},
        "floating": [{ "id": "dock", "edge": "bottom", "content": { "mod": "clock" } }]
    }))
    .unwrap()
}

#[test]
fn takeover_layout_without_stage_opens_settings_as_modal() {
    assert!(settings_as_modal(&takeover_layout()));
    assert!(!settings_as_modal(
        &ComposedWorkspace::studio_reference(false).layout
    ));
    let mut ws = ComposedWorkspace::studio_reference(false);
    ws.layout = takeover_layout();
    ws.theme.takeover = true;
    let keys: Vec<_> = mount_specs(&ws).into_iter().map(|m| m.mount_key).collect();
    assert_eq!(keys, vec!["block:desk", "float:dock"]);
}

#[test]
fn mini_player_override_resolves_size_and_falls_back_on_error() {
    assert_eq!(resolve_mini_view(None, None, false), MiniView::Native);
    let ov = MiniPlayerOverride {
        mod_name: "retro-mini".into(),
        props: json!({}),
        size: Some([420.0, 140.0]),
    };
    let view = resolve_mini_view(Some(&ov), None, false);
    assert_eq!(view, MiniView::Mod { w: 420.0, h: 140.0 });
    assert_eq!(view.window_size(), (420.0, 140.0));
    let absurd = MiniPlayerOverride {
        size: Some([99_999.0, -3.0]),
        ..ov.clone()
    };
    let (w, h) = resolve_mini_view(Some(&absurd), None, false).window_size();
    assert!(w <= 1200.0 && h >= 60.0);
    let sized_default = MiniPlayerOverride {
        size: None,
        ..ov.clone()
    };
    assert_eq!(
        resolve_mini_view(Some(&sized_default), None, false).window_size(),
        (MINI_WIDTH, MINI_HEIGHT)
    );
    match resolve_mini_view(Some(&ov), Some("render budget exceeded"), false) {
        MiniView::Error { detail, w, h } => {
            assert!(detail.contains("budget"));
            assert_eq!((w, h), (420.0, 140.0));
        }
        other => panic!("expected error card, got {other:?}"),
    }
    let fell_back = resolve_mini_view(Some(&ov), Some("boom"), true);
    assert_eq!(fell_back, MiniView::Native);
    assert_eq!(fell_back.window_size(), (MINI_WIDTH, MINI_HEIGHT));
}

#[test]
fn divider_drag_persists_clamped_size_into_state_dir() {
    assert_eq!(clamp_divider(300.0, 50.0, Some(100.0), Some(320.0)), 320.0);
    assert_eq!(clamp_divider(300.0, -500.0, Some(100.0), None), 100.0);
    assert_eq!(clamp_divider(300.0, f32::NAN, None, None), 300.0);

    let root = std::env::temp_dir().join(format!("orbis-shell-host-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).unwrap();
    let mut ws = ComposedWorkspace::studio_reference(false);
    let props = ws.layout.root.find_by_id_mut("stage").unwrap().props_mut();
    props.size = Some(NodeSize::Px { px: 500.0 });
    props.min = Some(200.0);
    props.max = Some(640.0);

    let saved = persist_divider_size(&home, &mut ws, "stage", 9_000.0).unwrap();
    assert_eq!(saved, 640.0);
    let state = load_layout_click_state(&home, "studio-reference").expect("state written");
    assert_eq!(state.sizes.get("stage"), Some(&640.0));
    assert_eq!(state.source_hash, ws.layout_hash);
    let node = ws.layout.root.find_by_id("stage").unwrap();
    assert_eq!(node.props().size, Some(NodeSize::Px { px: 640.0 }));

    assert_eq!(
        persist_divider_size(&home, &mut ws, "stage", 10.0).unwrap(),
        200.0
    );
    assert!(persist_divider_size(&home, &mut ws, "missing", 10.0).is_err());
    let _ = std::fs::remove_dir_all(&root);
}
