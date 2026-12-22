#![allow(clippy::unwrap_used)]

use gpui::Keystroke;
use orbis_deck::{OrbisHome, ThemePack, studio_reference_layout_v2};
use orbis_shell::{AnimSpec, OrbisHostSnapshot, UiNodeKind, UiNodeSpec};
use orbis_ui::frame_loop::{FrameDemand, should_request_next_frame, tree_motion};
use orbis_ui::keymap::keystroke_chord;
use orbis_ui::shell_state::ShellHostState;
use orbis_ui::workspace_sync::reset_workspace_safe;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn temp_home(tag: &str) -> (PathBuf, OrbisHome) {
    let root = std::env::temp_dir().join(format!("orbis-t3-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).unwrap();
    (root, home)
}

fn write_theme(root: &Path, slug: &str, layout: &str) {
    let mut pack = ThemePack::studio_reference();
    pack.id = slug.into();
    pack.name = slug.into();
    let mut v = serde_json::to_value(&pack).unwrap();
    v["layout"] = json!(layout);
    fs::write(root.join(format!("themes/{slug}.json")), v.to_string()).unwrap();
}

fn reset_siblings(dir: &Path, stem: &str) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with(stem) && n.contains(".reset-")
        })
        .count()
}

#[test]
fn frame_loop_is_0hz_idle_and_120hz_only_with_live_motion() {
    let idle = FrameDemand::default();
    assert!(!should_request_next_frame(idle));
    let paused_meter = FrameDemand { meter_visible: true, ..idle };
    assert!(!should_request_next_frame(paused_meter));
    let playing_hidden = FrameDemand { playing: true, ..idle };
    assert!(!should_request_next_frame(playing_hidden));
    assert!(should_request_next_frame(FrameDemand { playing: true, meter_visible: true, ..idle }));
    for d in [FrameDemand { native_anim: true, ..idle }, FrameDemand { transient: true, ..idle }, FrameDemand { dragging: true, ..idle }] {
        assert!(should_request_next_frame(d));
    }

    let mut tree = UiNodeSpec::new(UiNodeKind::Div);
    assert_eq!(tree_motion(&tree), (false, false));
    tree.children.push(UiNodeSpec::new(UiNodeKind::VuMeter { label: None, style: None }));
    assert_eq!(tree_motion(&tree), (false, true));
    // A still loop and a transition do not keep frames coming by themselves.
    let mut still = UiNodeSpec::new(UiNodeKind::Div);
    still.anims.push(AnimSpec::Spin { period_ms: 0 });
    still.anims.push(AnimSpec::Transition { prop: orbis_shell::AnimProp::Opacity, duration_ms: 300, ease: orbis_shell::Ease::Out, delay_ms: 0, from: None });
    tree.children.push(still);
    assert_eq!(tree_motion(&tree), (false, true));
    let mut spinner = UiNodeSpec::new(UiNodeKind::Div);
    spinner.anims.push(AnimSpec::Spin { period_ms: 900 });
    tree.children.push(spinner);
    assert_eq!(tree_motion(&tree), (true, true));
    // What follows the music moves only while it plays.
    let mut lamp = UiNodeSpec::new(UiNodeKind::Div);
    let (prop, source) = (orbis_shell::AnimProp::Height, orbis_shell::LevelSource::Left);
    lamp.anims.push(AnimSpec::Level { prop, source, from: 0.0, to: 9.0, band: 0, of: 0, steps: 0 });
    assert_eq!(tree_motion(&lamp), (false, true));
}

#[test]
fn reset_workspace_safe_sets_broken_personal_files_aside_and_restores_studio_reference() {
    let (root, home) = temp_home("reset");
    write_theme(&root, "mine", "mine");
    fs::write(root.join("layouts/mine.json"), "{ broken").unwrap();
    fs::write(root.join("layouts/.state/mine.json"), "{}").unwrap();
    fs::write(root.join("keys.json"), r#"{ "global": { "space": 42 } }"#).unwrap();
    fs::write(root.join("settings.json"), r#"{ "theme": "mine", "zoom": 1.25 }"#).unwrap();

    let st = ShellHostState::open(Some(home.clone()), false);
    assert_eq!(st.workspace.theme.id, "studio-reference", "broken layout falls back");

    let moved = reset_workspace_safe(&home, "mine").unwrap();
    assert_eq!(moved.len(), 4, "theme, layout, layout state, keys: {moved:?}");
    assert!(!root.join("themes/mine.json").exists());
    assert!(!root.join("layouts/mine.json").exists());
    assert!(!root.join("keys.json").exists());
    assert_eq!(reset_siblings(&root.join("themes"), "mine.json"), 1);
    assert_eq!(reset_siblings(&root.join("layouts"), "mine.json"), 1);
    assert_eq!(reset_siblings(&root, "keys.json"), 1);

    let settings: serde_json::Value = serde_json::from_slice(&fs::read(root.join("settings.json")).unwrap()).unwrap();
    assert_eq!(settings["theme"], "studio-reference");
    assert_eq!(settings["zoom"], 1.25, "unrelated settings survive the reset");

    let st = ShellHostState::open(Some(home), false);
    assert_eq!(st.workspace.theme.id, "studio-reference");
    assert_eq!(st.workspace.layout.id, studio_reference_layout_v2().id);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn live_reload_keeps_last_good_theme_when_an_edit_breaks_it() {
    let (root, home) = temp_home("reload");
    write_theme(&root, "mine", "studio-reference");
    fs::write(root.join("settings.json"), r#"{ "theme": "mine" }"#).unwrap();
    let mut st = ShellHostState::open(Some(home), false);
    assert_eq!(st.workspace.theme.id, "mine");

    fs::write(root.join("themes/mine.json"), "{ not json").unwrap();
    st.reload(&OrbisHostSnapshot::default());
    assert_eq!(st.workspace.theme.id, "mine", "last good theme stays active");
    assert!(root.join("themes/mine.error").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn scoped_keys_dispatch_ui_commands_and_escape_hatches_stay_unrebindable() {
    let (root, home) = temp_home("keys");
    write_theme(&root, "mine", "studio-reference");
    write_theme(&root, "other", "studio-reference");
    fs::write(root.join("settings.json"), r#"{ "theme": "mine" }"#).unwrap();
    fs::write(
        root.join("keys.json"),
        r#"{
          "global": { "cmd-1": "layout.hide", "cmd-shift-r": "theme.switch" },
          "theme:mine": { "cmd-1": { "command": "theme.switch", "args": { "id": "other" } } },
          "player": { "space": "playback.toggle" }
        }"#,
    )
    .unwrap();
    let mut st = ShellHostState::open(Some(home), false);

    let chord = keystroke_chord(&Keystroke::parse("cmd-1").unwrap());
    let action = st.resolve_key(&chord, false).expect("theme scope wins");
    assert_eq!(action.command, "theme.switch");
    let out = st.run_workspace_command(&action.command, &action.args, &OrbisHostSnapshot::default()).expect("workspace command").expect("ok");
    assert_eq!(out["theme"], "other");
    assert_eq!(st.workspace.theme.id, "other");
    assert_eq!(st.settings.theme, "other");

    let hide = st.resolve_key(&chord, false).expect("falls back to global");
    assert_eq!(hide.command, "layout.hide");
    st.run_workspace_command("layout.hide", &json!({ "node_id": "sidebar" }), &OrbisHostSnapshot::default()).unwrap().unwrap();
    let sidebar = st.workspace.layout.root.find_by_id("sidebar").unwrap();
    assert!(sidebar.props().hidden);

    let space = keystroke_chord(&Keystroke::parse("space").unwrap());
    assert_eq!(st.resolve_key(&space, true).unwrap().command, "playback.toggle");
    assert!(st.resolve_key(&space, false).is_none());

    for hatch in ["cmd-shift-r", "ctrl-alt-shift-escape"] {
        let chord = keystroke_chord(&Keystroke::parse(hatch).unwrap());
        assert_eq!(st.resolve_key(&chord, false).unwrap().command, "app.reset");
    }
    let _ = fs::remove_dir_all(&root);
}
