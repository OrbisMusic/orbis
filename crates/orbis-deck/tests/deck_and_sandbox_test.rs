#![allow(clippy::unwrap_used)]

use orbis_deck::{DeckLayout, DeckSandbox, DeckStore, DeckTheme, VirtualNode, export_orbis_deck_dts};
use std::fs;
use std::time::{Duration, Instant};

#[test]
fn layout_presets_auto_clone_and_reset_safe_from_malformed_json() {
    let dir = std::env::temp_dir().join(format!("orbis-deck-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let store = DeckStore::open(&dir).expect("open deck store");
    let builtin = store.load("analog-vu-rack");
    assert!(builtin.layout.builtin);

    let cloned = builtin.layout.clone_personal("My Studio Deck");
    assert!(!cloned.builtin);
    assert!(cloned.id.starts_with("personal/"));

    let saved_id = store.save_personal("My Studio Deck", cloned, DeckTheme::default(), None).unwrap();
    assert_eq!(saved_id, "personal/my-studio-deck");
    assert!(store.load("analog-vu-rack").layout.builtin, "shipped preset must stay immutable");

    let recovered = DeckLayout::from_json_or_safe("{not valid json!!!");
    assert_eq!(recovered.id, "studio-reference");

    let dts = export_orbis_deck_dts(&dir).unwrap();
    assert!(fs::read_to_string(dts).unwrap().contains("interface OrbisWidgetState"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_new_personal_never_overwrites_existing_deck() {
    let dir = std::env::temp_dir().join(format!("orbis-deck-new-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let store = DeckStore::open(&dir).unwrap();
    let layout = store.load("studio-reference").layout;
    let first = store.save_new_personal("My Deck", layout.clone(), DeckTheme::default(), Some("function render(s){}")).unwrap();
    let second = store.save_new_personal("my-deck", layout, DeckTheme::default(), None).unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("personal/my-deck", "personal/my-deck-2"));
    assert!(store.load(&first).widget_js.is_some(), "first deck's main.js must survive");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn quickjs_sandbox_stops_infinite_loop_oom_and_materializes_valid_tree() {
    let sandbox = DeckSandbox::new(8 * 1024 * 1024, Duration::from_millis(16));
    let state = r#"{"playing":true,"trackTitle":"So What","peakL":0.7,"peakR":0.6}"#;

    let t0 = Instant::now();
    let loop_out = sandbox.render_widget("function render(s){ while(true){} }", state);
    assert!(loop_out.tripped, "infinite loop must trip interrupt handler");
    assert!(t0.elapsed() < Duration::from_millis(250));
    assert!(matches!(loop_out.node, VirtualNode::ErrorCard { .. }));

    let oom_out = sandbox.render_widget("function render(s){ const a = new Uint8Array(16000000); return {type:'text',value:''+a.length}; }", state);
    assert!(oom_out.tripped, "16MB allocation must hit 8MB cap cleanly");
    assert!(matches!(oom_out.node, VirtualNode::ErrorCard { .. }));

    let ok_out = sandbox.render_widget(
        "function render(s){ return {type:'flex', direction:'row', gap:8, children:[{type:'text', value:s.trackTitle, accent:true}, {type:'vu_meter', label:'Main'}]}; }",
        state,
    );
    assert!(!ok_out.tripped, "valid widget failed: {:?}", ok_out.error);
    match ok_out.node {
        VirtualNode::Flex { children, .. } => assert_eq!(children.len(), 2),
        other => panic!("expected Flex node, got {other:?}"),
    }
}
