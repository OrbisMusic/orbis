use orbis_deck::{
    LayoutClickState, LayoutNodeV2, LayoutTree, NodeSize, OrbisHome, StackActive, UserSettings,
    resolve_workspace, save_layout_click_state,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("orbis-deck-t3e-{tag}-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    (root.clone(), OrbisHome::open(root).expect("open home"))
}

fn cfg(theme: &str) -> UserSettings {
    UserSettings {
        theme: theme.into(),
        ..Default::default()
    }
}

#[test]
fn weight_size_ignores_pixel_bounds_and_drag_resize_converts_to_px() {
    let (root, home) = fresh_home("weight-bounds");
    let raw = r#"{"id":"w","name":"W","root":{"kind":"row","id":"root","children":[{"kind":"block","id":"stage","size":{"weight":1.0},"min":240,"max":1200,"content":{"native":"stage"}}]}}"#;
    let mut tree: LayoutTree = serde_json::from_str(raw).unwrap();
    tree.validate_and_normalize().expect("valid weight layout");
    let LayoutNodeV2::Row { children, .. } = &tree.root else {
        panic!("row")
    };
    assert_eq!(
        children[0].props().size,
        Some(NodeSize::Weight { weight: 1.0 })
    );

    fs::write(home.paths().layouts.join("w.json"), raw).unwrap();
    fs::write(
        home.paths().themes.join("tw.json"),
        r#"{"id":"tw","name":"TW","layout":"w"}"#,
    )
    .unwrap();
    let clicks = LayoutClickState {
        source_hash: blake3::hash(raw.as_bytes()).to_hex().to_string(),
        sizes: BTreeMap::from([("stage".into(), 320.0)]),
        ..Default::default()
    };
    save_layout_click_state(&home, "w", &clicks).unwrap();

    let ws = resolve_workspace(&home, &cfg("tw"), false, &BTreeMap::new(), None);
    let LayoutNodeV2::Row { children, .. } = &ws.layout.root else {
        panic!("row")
    };
    assert_eq!(children[0].props().size, Some(NodeSize::Px { px: 320.0 }));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stack_active_stale_click_ignored_when_baseline_empty_or_active_omitted() {
    let (root, home) = fresh_home("stack-stale");
    let raw_v1 = r#"{"id":"st","name":"St","root":{"kind":"stack","id":"tabs","children":[{"kind":"block","id":"home","content":{"native":"home"}},{"kind":"block","id":"stage","content":{"native":"stage"}}]}}"#;
    let raw_v2 = r#"{"id":"st","name":"St","root":{"kind":"stack","id":"tabs","children":[{"kind":"block","id":"home","content":{"native":"home"}},{"kind":"block","id":"stage","content":{"native":"stage"}},{"kind":"block","id":"empty","content":{"native":"empty"}}]}}"#;
    fs::write(home.paths().layouts.join("st.json"), raw_v2).unwrap();
    fs::write(
        home.paths().themes.join("ts.json"),
        r#"{"id":"ts","name":"TS","layout":"st"}"#,
    )
    .unwrap();

    // Uncaptured baseline + hash mismatch + omitted active must NOT match None == None.
    let stale = LayoutClickState {
        source_hash: blake3::hash(raw_v1.as_bytes()).to_hex().to_string(),
        stack_active: BTreeMap::from([("tabs".into(), StackActive::Index(1))]),
        ..Default::default()
    };
    save_layout_click_state(&home, "st", &stale).unwrap();
    let ws1 = resolve_workspace(&home, &cfg("ts"), false, &BTreeMap::new(), None);
    let LayoutNodeV2::Stack { active, .. } = &ws1.layout.root else {
        panic!("stack")
    };
    assert_eq!(*active, None);

    // Captured baseline with omitted active (None) preserves unedited stack click,
    // but rejects override once the file explicitly sets active.
    let v1_tree: LayoutTree = serde_json::from_str(raw_v1).unwrap();
    let mut tracked = stale;
    tracked.capture_baseline(&v1_tree);
    save_layout_click_state(&home, "st", &tracked).unwrap();
    let ws2 = resolve_workspace(&home, &cfg("ts"), false, &BTreeMap::new(), None);
    let LayoutNodeV2::Stack { active, .. } = &ws2.layout.root else {
        panic!("stack")
    };
    assert_eq!(*active, Some(StackActive::Index(1)));

    let raw_v3 = raw_v2.replace(r#""id":"tabs","#, r#""id":"tabs","active":0,"#);
    fs::write(home.paths().layouts.join("st.json"), raw_v3).unwrap();
    let ws3 = resolve_workspace(&home, &cfg("ts"), false, &BTreeMap::new(), None);
    let LayoutNodeV2::Stack { active, .. } = &ws3.layout.root else {
        panic!("stack")
    };
    assert_eq!(*active, Some(StackActive::Index(0)));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn stack_visibility_only_counts_active_child_and_header() {
    let inactive_stage = serde_json::from_str::<LayoutTree>(
        r#"{"id":"s1","name":"S1","root":{"kind":"stack","id":"tabs","active":0,"children":[{"kind":"block","id":"home","content":{"native":"home"}},{"kind":"block","id":"stage","content":{"native":"stage"}}]}}"#,
    )
    .unwrap();
    assert!(!inactive_stage.has_stage_or_settings());

    let active_by_id = serde_json::from_str::<LayoutTree>(
        r#"{"id":"s2","name":"S2","root":{"kind":"stack","id":"tabs","active":"cfg","children":[{"kind":"block","id":"home","content":{"native":"home"}},{"kind":"block","id":"cfg","content":{"native":"settings"}}]}}"#,
    )
    .unwrap();
    assert!(active_by_id.has_stage_or_settings());

    let header_settings = serde_json::from_str::<LayoutTree>(
        r#"{"id":"s3","name":"S3","root":{"kind":"stack","id":"tabs","active":0,"header":{"kind":"block","id":"hdr","content":{"native":"settings"}},"children":[{"kind":"block","id":"home","content":{"native":"home"}}]}}"#,
    )
    .unwrap();
    assert!(header_settings.has_stage_or_settings());

    let first_visible = serde_json::from_str::<LayoutTree>(
        r#"{"id":"s4","name":"S4","root":{"kind":"stack","id":"tabs","children":[{"kind":"block","id":"home","hidden":true,"content":{"native":"home"}},{"kind":"block","id":"stage","content":{"native":"stage"}}]}}"#,
    )
    .unwrap();
    assert!(first_visible.has_stage_or_settings());
}

#[test]
fn floating_hidden_click_and_detailed_error_files_work() {
    let (root, home) = fresh_home("float-err");
    let raw = r#"{"id":"fl","name":"Fl","root":{"kind":"block","id":"home","content":{"native":"home"}},"floating":[{"id":"drawer","content":{"native":"stage"},"edge":"right"}]}"#;
    fs::write(home.paths().layouts.join("fl.json"), raw).unwrap();
    fs::write(
        home.paths().themes.join("tf.json"),
        r#"{"id":"tf","name":"TF","layout":"fl"}"#,
    )
    .unwrap();

    let mut clicks = LayoutClickState {
        source_hash: blake3::hash(raw.as_bytes()).to_hex().to_string(),
        hidden: BTreeMap::from([("drawer".into(), true)]),
        ..Default::default()
    };
    let tree: LayoutTree = serde_json::from_str(raw).unwrap();
    clicks.capture_baseline(&tree);
    save_layout_click_state(&home, "fl", &clicks).unwrap();

    let ws = resolve_workspace(&home, &cfg("tf"), false, &BTreeMap::new(), None);
    assert!(ws.layout.floating[0].hidden);
    assert!(!ws.has_stage_or_settings);

    // Baseline preserves floating hidden click across unrelated file edit.
    let edited = raw.replace(r#""edge":"right""#, r#""edge":"left""#);
    fs::write(home.paths().layouts.join("fl.json"), edited).unwrap();
    let ws2 = resolve_workspace(&home, &cfg("tf"), false, &BTreeMap::new(), None);
    assert!(ws2.layout.floating[0].hidden);

    // Broken JSON writes underlying serde_json line/column details into .error files.
    fs::write(home.paths().themes.join("tf.json"), "{ bad json").unwrap();
    let _ = resolve_workspace(&home, &cfg("tf"), false, &BTreeMap::new(), Some(&ws2));
    let theme_err = fs::read_to_string(home.paths().themes.join("tf.error")).unwrap();
    assert!(
        theme_err.contains("line 1 column"),
        "missing detail: {theme_err}"
    );

    fs::write(
        home.paths().themes.join("tf.json"),
        r#"{"id":"tf","name":"TF","layout":"fl"}"#,
    )
    .unwrap();
    fs::write(home.paths().layouts.join("fl.json"), "{ bad layout").unwrap();
    let _ = resolve_workspace(&home, &cfg("tf"), false, &BTreeMap::new(), Some(&ws2));
    let layout_err = fs::read_to_string(home.paths().layouts.join("fl.error")).unwrap();
    assert!(
        layout_err.contains("line 1 column"),
        "missing detail: {layout_err}"
    );
    let _ = fs::remove_dir_all(&root);
}
