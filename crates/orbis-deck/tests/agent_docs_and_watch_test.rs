use orbis_deck::{
    COMMAND_CATALOG, HomeChangeKind, HomeHotWatcher, NativeSlot, ORBIS_API_DTS, ORBIS_UI_DTS,
    OrbisHome, classify_home_path, render_agents_md, render_orbis_api_dts, render_orbis_ui_dts,
    write_agent_docs,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_temp_root(tag: &str) -> PathBuf {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "orbis-deck-docs-watch-{tag}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn agents_md_and_dts_cover_every_command_slot_and_spec_rule() {
    let agents = render_agents_md();
    assert_eq!(
        render_orbis_api_dts(),
        ORBIS_API_DTS,
        "ORBIS_API_DTS drifted"
    );
    assert_eq!(render_orbis_ui_dts(), ORBIS_UI_DTS, "ORBIS_UI_DTS drifted");
    for dts in [ORBIS_API_DTS, ORBIS_UI_DTS] {
        for line in dts.lines() {
            assert!(
                !line.starts_with("export ") && !line.starts_with("import "),
                "top-level export/import breaks ambient module declaration: {line}"
            );
        }
    }

    for cmd in COMMAND_CATALOG {
        assert!(agents.contains(cmd.name), "AGENTS.md missing {}", cmd.name);
        let quoted = format!("\"{}\"", cmd.name);
        assert!(
            ORBIS_API_DTS.contains(&quoted),
            "ORBIS_API_DTS missing {}",
            cmd.name
        );
    }
    for slot in NativeSlot::ALL {
        let name = slot.as_str();
        assert!(agents.contains(name), "AGENTS.md missing slot {name}");
        let quoted = format!("\"{name}\"");
        assert!(
            ORBIS_UI_DTS.contains(&quoted),
            "ORBIS_UI_DTS missing {name}"
        );
    }

    let doc_needles = [
        "~/.config/orbis-music/",
        "$ORBIS_HOME",
        "$XDG_CONFIG_HOME",
        "AGENTS.local.md",
        "mod.json",
        "What it touches",
        "settings.json",
        "installed.json",
        "RECIPE.md",
        "preview.png",
        "orbis-mod",
        "orbis-theme",
        "Read ~/.config/orbis-music/AGENTS.md, then add this mod:",
        "orbis do",
        "orbis check",
        "orbis status",
        "orbis commands",
        "orbis shot",
        "orbis --skill",
        "keys.json",
        "cmd-shift-r",
        "ctrl-alt-shift-escape",
    ];
    for needle in doc_needles {
        assert!(agents.contains(needle), "AGENTS.md missing {needle}");
    }
    for cap in ["net", "fs", "exec"] {
        assert!(agents.contains(cap), "AGENTS.md missing capability {cap}");
    }

    let api_sigs = "\
        playback( currentTrack( queue( tracks( albums( playlists( ledger( dsp( targets( \
        theme( themes( mods( settings( layout( placement( props< window( keys( checking( \
        run< openOverlay( closeOverlay( notify( shared< setShared( fetch( readTextFile( \
        writeTextFile( exec(";
    for sig in api_sigs.split_whitespace() {
        assert!(ORBIS_API_DTS.contains(sig), "ORBIS_API_DTS missing {sig}");
    }

    let ui_sigs = "\
        div( h_flex( v_flex( text( svg( image( input( button( scroll_area( virtual_list( \
        native( vu_meter( spectrum( waveform( cover_art( peq_canvas( frames( spin( \
        loop_anim( transition( on_click( on_mouse_down( on_hover( on_key_down( \
        on_scroll_wheel( on_window_mouse_move( on_window_mouse_up( on_size_change( NativeSlot";
    for sig in ui_sigs.split_whitespace() {
        assert!(ORBIS_UI_DTS.contains(sig), "ORBIS_UI_DTS missing {sig}");
    }
    assert!(ORBIS_UI_DTS.contains("class View"));
    assert!(ORBIS_UI_DTS.contains("class InputState"));
    assert!(ORBIS_UI_DTS.contains("class ScrollHandle"));
}

#[test]
fn write_agent_docs_writes_three_files_and_never_touches_agents_local() {
    let root = fresh_temp_root("write");
    let home = OrbisHome::open(root.clone()).expect("open home");

    write_agent_docs(&home).expect("write docs first time");
    let p = home.paths();
    assert!(!root.join("AGENTS.local.md").exists());
    assert_eq!(
        fs::read_to_string(&p.agents_md).unwrap(),
        render_agents_md()
    );
    assert_eq!(fs::read_to_string(&p.orbis_dts).unwrap(), ORBIS_API_DTS);
    assert_eq!(fs::read_to_string(&p.orbis_ui_dts).unwrap(), ORBIS_UI_DTS);

    let local_path = root.join("AGENTS.local.md");
    fs::write(&local_path, "personal notes stay intact").unwrap();
    fs::write(&p.agents_md, "stale docs").unwrap();

    write_agent_docs(&home).expect("write docs refresh");
    write_agent_docs(&home).expect("write docs idempotent");
    let local_after = fs::read_to_string(&local_path).unwrap();
    assert_eq!(local_after, "personal notes stay intact");
    assert_eq!(
        fs::read_to_string(&p.agents_md).unwrap(),
        render_agents_md()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn classify_home_path_maps_edits_and_ignores_generated_or_internal_files() {
    let root = Path::new("/tmp/orbis-home-unit");
    let cases = [
        ("settings.json", HomeChangeKind::Settings),
        ("keys.json", HomeChangeKind::Keys),
        (
            "layouts/studio-reference.json",
            HomeChangeKind::Layout("studio-reference".into()),
        ),
        (
            "themes/retro-98.json",
            HomeChangeKind::Theme("retro-98".into()),
        ),
        (
            "mods/status-bar/main.js",
            HomeChangeKind::Mod("status-bar".into()),
        ),
        (
            "mods/status-bar/sub/helper.js",
            HomeChangeKind::Mod("status-bar".into()),
        ),
        (
            "fonts/Inter.ttf",
            HomeChangeKind::Asset("fonts/Inter.ttf".into()),
        ),
        (
            "assets/wallpaper.png",
            HomeChangeKind::Asset("assets/wallpaper.png".into()),
        ),
    ];
    for (rel, expected) in cases {
        assert_eq!(
            classify_home_path(root, &root.join(rel)),
            Some(expected),
            "case {rel}"
        );
    }

    let ignored = "\
        AGENTS.md AGENTS.local.md orbis.d.ts orbis-ui.d.ts mods/status-bar/types.d.ts \
        settings.error keys.error themes/retro-98.error mods/status-bar.error \
        mods/status-bar/mod.error installed.json shared.json shared.json.corrupt-1234 \
        keys.json.reset-1234 ui.sock layouts/.state/studio-reference.json \
        data/status-bar.json .tmp-999-1 themes/.tmp-999-1 mods/status-bar/.DS_Store \
        layouts themes mods mods/status-bar themes/nested/retro.json";
    for rel in ignored.split_whitespace() {
        assert_eq!(
            classify_home_path(root, &root.join(rel)),
            None,
            "ignored {rel}"
        );
    }
    assert_eq!(
        classify_home_path(root, &root.join("layouts/bad slug.json")),
        None
    );
    assert_eq!(
        classify_home_path(root, Path::new("/outside/settings.json")),
        None
    );
}

#[test]
fn home_hot_watcher_receives_classified_edits_and_ignores_internal_files() {
    let root = fresh_temp_root("watch");
    let home = OrbisHome::open(root.clone()).expect("open home");
    let watcher = HomeHotWatcher::start(&home).expect("start HomeHotWatcher");
    thread::sleep(Duration::from_millis(80));

    write_agent_docs(&home).expect("write docs");
    fs::write(root.join("AGENTS.local.md"), "notes").unwrap();
    fs::write(root.join("settings.error"), "err").unwrap();
    fs::write(root.join("installed.json"), "{}").unwrap();
    fs::write(root.join("shared.json"), "{}").unwrap();
    fs::write(home.paths().layout_state.join("studio.json"), "{}").unwrap();
    fs::write(home.paths().data.join("status-bar.json"), "{}").unwrap();
    fs::write(root.join(".tmp-ignored"), "tmp").unwrap();

    fs::write(root.join("settings.json"), r#"{"zoom":1.1}"#).unwrap();
    fs::write(home.paths().themes.join("night.json"), r#"{"id":"night"}"#).unwrap();
    let mod_dir = home.paths().mods.join("vu");
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(mod_dir.join("mod.json"), r#"{"name":"vu"}"#).unwrap();
    fs::write(mod_dir.join("main.js"), "export default class {}").unwrap();
    fs::write(home.paths().fonts.join("mono.ttf"), b"font-bytes").unwrap();

    let expected = HashSet::from([
        HomeChangeKind::Settings,
        HomeChangeKind::Theme("night".into()),
        HomeChangeKind::Mod("vu".into()),
        HomeChangeKind::Asset(PathBuf::from("fonts/mono.ttf")),
    ]);
    let mut seen = HashSet::new();
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !expected.is_subset(&seen) {
        let batch = watcher.drain_classified();
        let unique: HashSet<_> = batch.iter().collect();
        assert_eq!(unique.len(), batch.len(), "batch had duplicates: {batch:?}");
        seen.extend(batch);
        thread::sleep(Duration::from_millis(40));
    }

    assert_eq!(seen, expected, "unexpected or missing FSEvents items");
    let _ = fs::remove_dir_all(&root);
}
