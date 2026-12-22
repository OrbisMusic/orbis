//! A mod can be a whole player: `examples/js-boombox` and `examples/js-turntable` are, made only of what any mod can use.
#![allow(clippy::unwrap_used)]

use orbis_deck::{ModManifest, OrbisHome};
use orbis_shell::{AnimProp, AnimSample, AnimSpec, AudioLevels, LevelSource, ModVmInstance, OrbisHostSnapshot, UiNodeKind, UiNodeSpec, check_path};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name)
}

fn all<'a>(node: &'a UiNodeSpec, out: &mut Vec<&'a UiNodeSpec>) {
    out.push(node);
    node.children.iter().for_each(|c| all(c, out));
}

fn render(vm: &mut ModVmInstance, snap: &OrbisHostSnapshot) -> UiNodeSpec {
    let tree = vm.render_if_dirty(snap).clone();
    assert!(!vm.is_tripped(), "{:?}", vm.error_message());
    tree
}

#[test]
fn the_example_players_pass_check() {
    let root = std::env::temp_dir().join(format!("orbis-player-{}", std::process::id()));
    let home = OrbisHome::open(root.clone()).unwrap();
    for name in ["js-boombox", "js-turntable"] {
        for part in [format!("mods/{name}"), format!("layouts/{name}.json")] {
            let rep = check_path(&home, &example(name).join(&part));
            assert!(rep.ok && rep.warnings.is_empty(), "{part}: {:?} {:?}", rep.errors, rep.warnings);
        }
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_example_player_draws_turns_and_drags() {
    let mut snap = OrbisHostSnapshot { revision: 1, ..Default::default() };
    snap.playback = json!({ "playing": true, "elapsed": 60.0, "duration": 240.0, "volume": 50, "muted": false });
    snap.dsp = json!({ "bands": [{ "freq": 60, "gain": 0, "q": 1, "enabled": true }, { "freq": 1000, "gain": 0, "q": 1, "enabled": true }] });
    let manifest = ModManifest { name: "js-boombox".into(), ..Default::default() };
    let mut vm = ModVmInstance::mount(&example("js-boombox").join("mods/js-boombox"), manifest, json!({}), false, &snap).unwrap();
    let tree = render(&mut vm, &snap);
    let mut nodes = Vec::new();
    all(&tree, &mut nodes);
    assert!(tree.events.window_drag);
    assert_eq!(nodes.iter().filter(|n| matches!(n.kind, UiNodeKind::Drawing { .. })).count(), 27, "the case, two cones, two caps, one icon, 21 bars");

    // The bass knob from 12 to 3 o'clock is a third of its range up: 8 of 12 dB, on its own band only.
    let bass = nodes.iter().find(|n| n.id.as_deref() == Some("bass")).unwrap();
    let (x, y) = ((223.8 - 3.0) * 1.5, (165.0 - 8.0) * 1.5);
    assert!(vm.dispatch_event(bass.events.mouse_down.unwrap(), json!({ "x": x, "y": y - 12.0 })).is_empty());
    let actions = vm.dispatch_event(tree.events.window_mouse_move.unwrap(), json!({ "x": x + 12.0, "y": y }));
    let actions = serde_json::to_string(&actions).unwrap();
    assert!(actions.contains(r#""index":0"#) && actions.contains(r#""gain_db":8"#) && !actions.contains(r#""index":1"#), "{actions}");

    // A trackpad's small moves add up: 3 points are 1%.
    let wheel = tree.events.scroll_wheel.unwrap();
    assert!(vm.dispatch_event(wheel, json!({ "deltaX": 0, "deltaY": 2 })).is_empty());
    let actions = serde_json::to_string(&vm.dispatch_event(wheel, json!({ "deltaX": 0, "deltaY": 2 }))).unwrap();
    assert!(actions.contains(r#""volume":51"#), "{actions}");
    vm.shutdown();
}

#[test]
fn pictures_come_from_the_mods_own_folder_only() {
    let dir = std::env::temp_dir().join(format!("orbis-art-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("mod")).unwrap();
    fs::write(dir.join("secret.svg"), "<svg/>").unwrap();
    std::os::unix::fs::symlink(dir.join("secret.svg"), dir.join("mod/link.svg")).unwrap();
    fs::write(dir.join("mod/knob.png"), "png").unwrap();
    let js = r#"import { View, div, image, drawing } from "orbis-ui";
        export default class A extends View { render() {
            return div().children(["knob.png", "../secret.svg", "link.svg", "gone.svg", "/cover.jpg"].map((p) => image(p)))
                .child(drawing(10, 20, `<rect width="5" height="5"/>`)); } }"#;
    fs::write(dir.join("mod/main.js"), js).unwrap();
    let snap = OrbisHostSnapshot::default();
    let mut vm = ModVmInstance::mount(&dir.join("mod"), ModManifest { name: "a".into(), ..Default::default() }, json!({}), false, &snap).unwrap();
    let tree = render(&mut vm, &snap);
    let knob = fs::canonicalize(dir.join("mod/knob.png")).unwrap().to_string_lossy().into_owned();
    let image = |path: &str| UiNodeKind::Image { path: path.into(), fit: None };
    let kinds: Vec<_> = tree.children.iter().map(|c| c.kind.clone()).collect();
    assert_eq!(kinds[..5], [image(&knob), UiNodeKind::Div, UiNodeKind::Div, UiNodeKind::Div, image("/cover.jpg")]);
    let UiNodeKind::Drawing { svg } = &kinds[5] else { panic!("{:?}", kinds[5]) };
    assert!(svg.text().contains(r#"viewBox="0 0 10 20""#), "{}", svg.text());
    assert_eq!(vm.check_warnings().len(), 3);
    vm.shutdown();
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn levels_follow_their_source_in_steps() {
    let levels = AudioLevels { channels: [0.5, f32::NAN], speakers: [1.0, 0.0], spectrum: &[0, 255, 128, 0], position: 0.25 };
    let at = |source, band, of, steps| {
        let anim = AnimSpec::Level { prop: AnimProp::Height, source, from: 10.0, to: 20.0, band, of, steps };
        match levels.sample(&anim) {
            Some(AnimSample::Scalar { value, .. }) => value,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!((at(LevelSource::Left, 0, 0, 0), at(LevelSource::Right, 0, 0, 0), at(LevelSource::SpeakerLeft, 0, 0, 0)), (15.0, 10.0, 20.0));
    assert_eq!((at(LevelSource::Band, 0, 2, 0), at(LevelSource::Band, 1, 2, 5), at(LevelSource::Band, 9, 2, 0)), (20.0, 14.0, 10.0));
    assert!(levels.sample(&AnimSpec::Spin { period_ms: 1 }).is_none());
}
