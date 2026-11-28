use orbis_deck::{
    OrbisHome, SHIPPED_ASSETS, ThemePack, UserSettings, load_mod_manifest, resolve_workspace,
    studio_reference_layout_v2, sync_shipped_workspace,
};
use orbis_shell::{
    CapabilityEnforcer, ModMountSpec, OrbisHostSnapshot, ShellRuntime, UiNodeKind, UiNodeSpec,
    check_path,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// QuickJS tests share one lock: the 16ms render budget trips under parallel debug load.
static VM_LOCK: Mutex<()> = Mutex::new(());

const THEMES: [&str; 4] = [
    "studio-reference",
    "analog-vu-rack",
    "minimal-glass",
    "retro-98",
];
const MODS: [&str; 5] = [
    "status-bar",
    "lyrics-panel",
    "mini-visualizer",
    "retro-98",
    "custom-toast",
];

fn synced_home(tag: &str) -> (PathBuf, OrbisHome) {
    let root = std::env::temp_dir().join(format!("orbis-shipped-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).expect("open home");
    let report = sync_shipped_workspace(&home, SHIPPED_ASSETS).expect("sync");
    assert!(report.rescued.is_empty());
    (root, home)
}

fn has_error_card(node: &UiNodeSpec) -> bool {
    matches!(node.kind, UiNodeKind::ErrorCard { .. }) || node.children.iter().any(has_error_card)
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() { count_files(&p) } else { 1 }
        })
        .sum()
}

#[test]
fn catalog_embeds_every_file_under_defaults() {
    let defaults = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../defaults");
    assert_eq!(count_files(&defaults), SHIPPED_ASSETS.len());
    assert_eq!(SHIPPED_ASSETS.len(), THEMES.len() * 2 + MODS.len() * 2);
}

#[test]
fn every_shipped_layout_theme_and_mod_passes_check() {
    let _vm = VM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, home) = synced_home("check");
    let p = home.paths();
    let mut targets: Vec<PathBuf> = THEMES
        .iter()
        .flat_map(|t| {
            [
                p.layouts.join(format!("{t}.json")),
                p.themes.join(format!("{t}.json")),
            ]
        })
        .collect();
    targets.extend(MODS.iter().map(|m| p.mods.join(m)));
    for target in &targets {
        // Retry only the 16ms budget trip: debug builds under parallel load can blow it on first mount.
        let mut rep = check_path(&home, target);
        for _ in 0..3 {
            if !rep.errors.iter().any(|e| e.contains("execution budget")) {
                break;
            }
            rep = check_path(&home, target);
        }
        assert!(rep.ok, "{}: {:?}", target.display(), rep.errors);
    }
    for m in MODS {
        let manifest = load_mod_manifest(&p.mods.join(m)).unwrap();
        assert_eq!(manifest.name, m);
        assert!(!manifest.title.is_empty() && !manifest.description.is_empty());
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn studio_reference_matches_builtin() {
    let (root, home) = synced_home("studio");
    let layout = fs::read(home.paths().layouts.join("studio-reference.json")).unwrap();
    let layout: orbis_deck::LayoutTree = serde_json::from_slice(&layout).unwrap();
    assert_eq!(layout, studio_reference_layout_v2());
    let theme = fs::read(home.paths().themes.join("studio-reference.json")).unwrap();
    let theme: ThemePack = serde_json::from_slice(&theme).unwrap();
    assert_eq!(theme, ThemePack::studio_reference());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn retro_98_is_a_takeover_theme_that_mounts_cleanly() {
    let _vm = VM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, home) = synced_home("retro");
    let mods: BTreeMap<_, _> = MODS
        .iter()
        .map(|m| {
            let man = load_mod_manifest(&home.paths().mods.join(m)).unwrap();
            (man.name.clone(), man)
        })
        .collect();
    let settings = UserSettings {
        theme: "retro-98".into(),
        ..UserSettings::default()
    };
    let ws = resolve_workspace(&home, &settings, false, &mods, None);
    assert_eq!(ws.theme.id, "retro-98");
    assert!(ws.theme.takeover);
    assert!(ws.auto_docked.is_empty());
    let mini = ws.theme.mini_player.as_ref().expect("custom mini player");
    assert_eq!(mini.mod_name, "retro-98");
    assert!(ws.layout.mounted_mod_names().contains("retro-98"));
    assert!(!home.paths().themes.join("retro-98.error").exists());

    let enforcer = Arc::new(CapabilityEnforcer::new(home.clone()));
    let mut rt = ShellRuntime::new(home.clone(), enforcer);
    let snap = OrbisHostSnapshot::default();
    let specs: Vec<ModMountSpec> = [("window", "{}"), ("mini", r#"{"role":"mini"}"#)]
        .iter()
        .map(|(key, props)| ModMountSpec {
            mount_key: (*key).into(),
            mod_name: "retro-98".into(),
            props: serde_json::from_str(props).unwrap(),
        })
        .collect();
    rt.sync_mounts(&specs, &snap);
    for _ in 0..3 {
        let tripped = specs.iter().any(|s| {
            rt.mount_error(&s.mount_key)
                .is_some_and(|e| e.contains("execution budget"))
        });
        if !tripped {
            break;
        }
        let _ = rt.reload_mod("retro-98", &snap);
    }
    for spec in &specs {
        let tree = rt.render_block(&spec.mount_key, &snap).clone();
        assert!(!has_error_card(&tree), "{}: {tree:?}", spec.mount_key);
        assert!(rt.mount_error(&spec.mount_key).is_none());
    }
    let window = rt.render_block("window", &snap).clone();
    assert!(
        embeds_stage(&window),
        "retro-98 window must embed native(stage)"
    );
    rt.shutdown_all();
    let _ = fs::remove_dir_all(root);
}

fn embeds_stage(node: &UiNodeSpec) -> bool {
    matches!(&node.kind, UiNodeKind::NativeSlot { slot } if *slot == orbis_deck::NativeSlot::Stage)
        || node.children.iter().any(embeds_stage)
}
