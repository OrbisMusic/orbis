use orbis_deck::{OrbisHome, ShippedAsset, sync_shipped_workspace};
use std::collections::HashMap;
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
fn shipped_sync_installs_updates_silently_and_rescues_edits() {
    let root = fresh_temp_root("sync");
    let home = OrbisHome::open(root.clone()).expect("open home");
    let agents_local = root.join("AGENTS.local.md");
    fs::write(&agents_local, "my personal notes").unwrap();

    let v1 = [
        ShippedAsset {
            rel_path: "mods/status-bar/mod.json",
            bytes: br#"{"name":"status-bar","version":"1.0"}"#,
        },
        ShippedAsset {
            rel_path: "mods/status-bar/main.js",
            bytes: b"export default () => 1;",
        },
        ShippedAsset {
            rel_path: "layouts/studio.json",
            bytes: br#"{"titlebar":"system"}"#,
        },
        ShippedAsset {
            rel_path: "themes/retro.json",
            bytes: br#"{"id":"retro"}"#,
        },
    ];

    let r1 = sync_shipped_workspace(&home, &v1).expect("v1 sync");
    assert_eq!(r1.updated.len(), 4);
    assert!(r1.rescued.is_empty());

    let installed: HashMap<String, String> =
        serde_json::from_str(&fs::read_to_string(&home.paths().installed).unwrap()).unwrap();
    assert_eq!(
        installed.get("mods/status-bar/main.js").map(String::as_str),
        Some(blake3::hash(b"export default () => 1;").to_hex().as_str())
    );

    let noop = sync_shipped_workspace(&home, &v1).expect("noop sync");
    assert!(noop.updated.is_empty());
    assert!(noop.rescued.is_empty());

    // Simulate user clicking divider state for studio layout, then v2 updates unmodified files silently.
    let state_file = home.paths().layout_state.join("studio.json");
    fs::write(&state_file, r#"{"hidden":["sidebar"]}"#).unwrap();

    let v2 = [
        ShippedAsset {
            rel_path: "mods/status-bar/mod.json",
            bytes: br#"{"name":"status-bar","version":"2.0"}"#,
        },
        ShippedAsset {
            rel_path: "mods/status-bar/main.js",
            bytes: b"export default () => 2;",
        },
        ShippedAsset {
            rel_path: "layouts/studio.json",
            bytes: br#"{"titlebar":"none"}"#,
        },
        ShippedAsset {
            rel_path: "themes/retro.json",
            bytes: br#"{"id":"retro","v":2}"#,
        },
    ];
    let r2 = sync_shipped_workspace(&home, &v2).expect("v2 silent update");
    assert_eq!(r2.updated.len(), 4);
    assert!(r2.rescued.is_empty());
    assert_eq!(
        fs::read_to_string(home.paths().mods.join("status-bar/main.js")).unwrap(),
        "export default () => 2;"
    );

    // User edits shipped mod, layout, and theme; v3 must rescue all three and preserve .state/.
    fs::write(
        home.paths().mods.join("status-bar/main.js"),
        b"user custom mod",
    )
    .unwrap();
    fs::write(
        home.paths().layouts.join("studio.json"),
        br#"{"custom":true}"#,
    )
    .unwrap();
    fs::write(
        home.paths().themes.join("retro.json"),
        br#"{"customTheme":true}"#,
    )
    .unwrap();

    let v3 = [
        ShippedAsset {
            rel_path: "mods/status-bar/mod.json",
            bytes: br#"{"name":"status-bar","version":"3.0"}"#,
        },
        ShippedAsset {
            rel_path: "mods/status-bar/main.js",
            bytes: b"export default () => 3;",
        },
        ShippedAsset {
            rel_path: "layouts/studio.json",
            bytes: br#"{"titlebar":"v3"}"#,
        },
        ShippedAsset {
            rel_path: "themes/retro.json",
            bytes: br#"{"id":"retro","v":3}"#,
        },
    ];
    let r3 = sync_shipped_workspace(&home, &v3).expect("v3 rescue");
    assert!(r3.rescued.iter().any(|s| s.contains("status-bar-edited")));
    assert!(r3.rescued.iter().any(|s| s.contains("studio-edited.json")));
    assert!(r3.rescued.iter().any(|s| s.contains("retro-edited.json")));

    assert_eq!(
        fs::read_to_string(home.paths().mods.join("status-bar-edited/main.js")).unwrap(),
        "user custom mod"
    );
    assert_eq!(
        fs::read_to_string(home.paths().mods.join("status-bar-edited/mod.json")).unwrap(),
        r#"{"name":"status-bar","version":"2.0"}"#
    );
    assert_eq!(
        fs::read_to_string(home.paths().layouts.join("studio-edited.json")).unwrap(),
        r#"{"custom":true}"#
    );
    assert_eq!(
        fs::read_to_string(home.paths().layout_state.join("studio-edited.json")).unwrap(),
        r#"{"hidden":["sidebar"]}"#
    );
    assert_eq!(
        fs::read_to_string(home.paths().themes.join("retro-edited.json")).unwrap(),
        r#"{"customTheme":true}"#
    );
    assert_eq!(
        fs::read_to_string(home.paths().mods.join("status-bar/main.js")).unwrap(),
        "export default () => 3;"
    );

    // Collision suffix -edited-2 when -edited already exists.
    fs::write(home.paths().layouts.join("studio.json"), br#"{"custom":2}"#).unwrap();
    let r4 = sync_shipped_workspace(&home, &v3).expect("v3 second rescue");
    assert!(
        r4.rescued
            .iter()
            .any(|s| s.contains("studio-edited-2.json"))
    );
    assert_eq!(
        fs::read_to_string(home.paths().layouts.join("studio-edited-2.json")).unwrap(),
        r#"{"custom":2}"#
    );
    assert_eq!(
        fs::read_to_string(home.paths().layout_state.join("studio-edited-2.json")).unwrap(),
        r#"{"hidden":["sidebar"]}"#
    );

    // AGENTS.local.md is never touched, even if an asset tries to target it.
    let rogue = [ShippedAsset {
        rel_path: "AGENTS.local.md",
        bytes: b"clobbered",
    }];
    let _ = sync_shipped_workspace(&home, &rogue).expect("skip agents local");
    assert_eq!(
        fs::read_to_string(&agents_local).unwrap(),
        "my personal notes"
    );

    let _ = fs::remove_dir_all(&root);
}
