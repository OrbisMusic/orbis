#![allow(clippy::unwrap_used)]

use orbis_deck::{
    BlockContent, LayoutNodeV2, NativeSlot, OrbisHome, SHIPPED_ASSETS, ThemePack, UserSettings, resolve_workspace, studio_reference_layout_v2,
    sync_shipped_workspace,
};
use orbis_shell::check_path;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const THEMES: [&str; 8] = ["studio-reference", "classic-amp", "float-amp", "cobalt-amp", "steel-amp", "boombox-amp", "pocket-amp", "head-amp"];

fn synced_home(tag: &str) -> (PathBuf, OrbisHome) {
    let root = std::env::temp_dir().join(format!("orbis-shipped-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).expect("open home");
    let report = sync_shipped_workspace(&home, SHIPPED_ASSETS).expect("sync");
    assert!(report.rescued.is_empty());
    (root, home)
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                count_files(&p)
            } else if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("LICENSE")) {
                0 // the licence of the sample packs is not an embedded asset
            } else {
                1
            }
        })
        .sum()
}

#[test]
fn catalog_embeds_every_file_under_defaults() {
    let defaults = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../defaults");
    assert_eq!(count_files(&defaults), SHIPPED_ASSETS.len());
    assert_eq!(SHIPPED_ASSETS.len(), THEMES.len() * 2);
}

#[test]
fn every_shipped_layout_and_theme_passes_check() {
    let (root, home) = synced_home("check");
    let p = home.paths();
    for target in THEMES.iter().flat_map(|t| [p.layouts.join(format!("{t}.json")), p.themes.join(format!("{t}.json"))]) {
        let rep = check_path(&home, &target);
        assert!(rep.ok, "{}: {:?}", target.display(), rep.errors);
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
fn the_players_are_takeover_themes_on_their_native_slots() {
    let (root, home) = synced_home("players");
    for (id, slot) in [
        ("classic-amp", NativeSlot::ClassicAmp),
        ("float-amp", NativeSlot::FloatAmp),
        ("cobalt-amp", NativeSlot::CobaltAmp),
        ("steel-amp", NativeSlot::MiniPlayer),
        ("boombox-amp", NativeSlot::BoomboxAmp),
        ("pocket-amp", NativeSlot::PocketAmp),
        ("head-amp", NativeSlot::HeadAmp),
    ] {
        let settings = UserSettings { theme: id.into(), ..UserSettings::default() };
        let ws = resolve_workspace(&home, &settings, false, &BTreeMap::new(), None);
        assert_eq!(ws.theme.id, id);
        assert!(ws.theme.takeover);
        assert!(ws.layout.mounted_mod_names().is_empty());
        let LayoutNodeV2::Block { content: BlockContent::Native { native }, .. } = &ws.layout.root else { panic!("one native block: {:?}", ws.layout.root) };
        assert_eq!(*native, slot);
        assert!(!home.paths().themes.join(format!("{id}.error")).exists());
    }
    let _ = fs::remove_dir_all(root);
}
