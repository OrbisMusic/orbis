use super::grid::{first_free, snap};
use super::model::{WidgetKind, WidgetSize, WidgetSkin, WidgetSpec, WidgetsFile, resolve_skin};
use super::store::{load, placement, save};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn spec(id: &str, size: WidgetSize, col: u16, row: u16) -> WidgetSpec {
    WidgetSpec { id: id.into(), kind: WidgetKind::NowPlaying, size, col, row, skin: None, opts: BTreeMap::new() }
}

fn tmp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("orbis-widgets-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn resolve_skin_precedence() {
    use WidgetSkin::*;
    assert_eq!(resolve_skin(Some(Neon), Some(Analog), Some(Glass)), Neon);
    assert_eq!(resolve_skin(None, Some(Analog), Some(Neon)), Analog);
    assert_eq!(resolve_skin(None, None, Some(Neon)), Neon);
    assert_eq!(resolve_skin(None, None, None), Glass);
}

#[test]
fn size_cells() {
    assert_eq!(WidgetSize::S.cells(), (2, 2));
    assert_eq!(WidgetSize::M.cells(), (4, 2));
    assert_eq!(WidgetSize::L.cells(), (4, 4));
}

#[test]
fn snap_clamps_to_screen() {
    let (col, row) = snap(5000.0, 5000.0, WidgetSize::L, 1440.0, 900.0);
    let (x, y, w, h) = super::grid::cell_rect(col, row, WidgetSize::L);
    assert!(x + w <= 1440.0 && y + h <= 900.0, "({x},{y},{w},{h}) leaves the screen");
    assert_eq!(snap(-50.0, -50.0, WidgetSize::S, 1440.0, 900.0), (0, 0));
}

#[test]
fn first_free_skips_occupied() {
    let taken = vec![spec("a", WidgetSize::M, 0, 0)];
    let (col, row) = first_free(&taken, WidgetSize::S, 16, 9).unwrap();
    assert!(col >= 4 || row >= 2, "landed on occupied cell ({col},{row})");
    assert!(first_free(&[spec("big", WidgetSize::L, 0, 0)], WidgetSize::L, 4, 4).is_none());
}

#[test]
fn roundtrip_json() {
    let mut s = spec("w1", WidgetSize::M, 3, 1);
    s.kind = WidgetKind::Spectrum;
    s.skin = Some(WidgetSkin::Neon);
    s.opts.insert("mode".into(), "waveform".into());
    let mut f = WidgetsFile::default();
    f.displays.insert("disp-A".into(), vec![s.clone()]);
    let back: WidgetsFile = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back.displays["disp-A"][0], s);
    assert_eq!(back.version, 1);
}

#[test]
fn load_corrupt_file_keeps_backup() {
    let d = tmp_dir("corrupt");
    let path = d.join("widgets.json");
    std::fs::write(&path, "{nope").unwrap();
    let f = load(&path);
    assert!(f.displays.is_empty());
    assert!(d.join("widgets.json.bad").exists());
}

#[test]
fn load_save_roundtrip_and_future_version() {
    let d = tmp_dir("roundtrip");
    let path = d.join("widgets.json");
    assert!(load(&path).displays.is_empty(), "missing file is an empty layout");
    let mut f = WidgetsFile::default();
    f.displays.insert("A".into(), vec![spec("w", WidgetSize::S, 1, 1)]);
    save(&path, &f).unwrap();
    assert_eq!(load(&path), f);
    std::fs::write(&path, r#"{"version":9,"displays":{}}"#).unwrap();
    assert!(load(&path).displays.is_empty());
    assert!(d.join("widgets.json.bad").exists());
}

#[test]
fn missing_display_falls_back_without_rewriting() {
    let mut f = WidgetsFile::default();
    f.displays.insert("MAIN".into(), vec![spec("m", WidgetSize::M, 0, 0)]);
    f.displays.insert("GONE".into(), vec![spec("g", WidgetSize::M, 0, 0)]);
    let before = f.clone();
    let placed = placement(&f, &["MAIN".to_string()], "MAIN", 16, 9);
    assert_eq!(f, before, "placement must not mutate the saved layout");
    assert_eq!(placed.len(), 2);
    assert!(placed.iter().all(|(d, _)| d == "MAIN"));
    let g = &placed.iter().find(|(_, s)| s.id == "g").unwrap().1;
    let m = &placed.iter().find(|(_, s)| s.id == "m").unwrap().1;
    assert!(!super::grid::overlaps(g, m), "fallback widget must not cover a native one");
}

#[test]
fn skin_tokens_distinct() {
    use super::skin::{MeterStyle, skin_tokens};
    assert_eq!(skin_tokens(WidgetSkin::Glass).radius, 22.0);
    assert_eq!(skin_tokens(WidgetSkin::Analog).radius, 10.0);
    assert_eq!(skin_tokens(WidgetSkin::Neon).radius, 18.0);
    assert_eq!(skin_tokens(WidgetSkin::Analog).meter, MeterStyle::Needle);
    assert_eq!(skin_tokens(WidgetSkin::Neon).meter, MeterStyle::NeonBars);
}

#[test]
fn widget_demand_idle_when_paused() {
    use super::kinds::widget_wants_frame;
    assert!(!widget_wants_frame(WidgetKind::Vu, false, false, false));
    assert!(widget_wants_frame(WidgetKind::Vu, true, false, false));
    assert!(!widget_wants_frame(WidgetKind::Vu, true, true, false));
    assert!(!widget_wants_frame(WidgetKind::UpNext, true, false, false));
    assert!(widget_wants_frame(WidgetKind::UpNext, false, false, true));
}

#[test]
fn needle_angle_maps_vu_range() {
    use super::kinds::vu::needle_deg;
    assert_eq!(needle_deg(-60.0), -48.0);
    assert_eq!(needle_deg(-100.0), -48.0);
    assert_eq!(needle_deg(3.0), 48.0);
    assert!(needle_deg(-20.0) < needle_deg(-3.0));
}

#[test]
fn quit_policy_table() {
    use super::lifecycle::{CloseAction, quit_policy};
    assert_eq!(quit_policy(0, false), CloseAction::Quit);
    assert_eq!(quit_policy(3, false), CloseAction::HideMain);
    assert_eq!(quit_policy(0, true), CloseAction::HideMain);
}

#[test]
fn menubar_label_when_forced() {
    use crate::menubar::status_label;
    assert_eq!(status_label(true, true, "So What".into(), false), Some("So What".to_string()));
    assert_eq!(status_label(true, false, "x".into(), false), None);
    assert_eq!(status_label(false, true, "x".into(), true), Some("x".to_string()));
    assert_eq!(status_label(false, false, String::new(), true), Some("Orbis".to_string()));
    assert_eq!(status_label(false, false, String::new(), false), None);
}

#[test]
fn upcoming_slots_after_current() {
    use super::kinds::up_next::upcoming_slots;
    assert_eq!(upcoming_slots(10, 2, 3), vec![3, 4, 5]);
    assert_eq!(upcoming_slots(4, 2, 7), vec![3]);
    assert!(upcoming_slots(3, 2, 3).is_empty());
}

#[test]
fn album_keys_dedupe_in_order() {
    use super::kinds::album_wall::distinct_keys;
    assert_eq!(distinct_keys(["b", "a", "b", "c", "a"], 9), vec!["b", "a", "c"]);
    assert_eq!(distinct_keys(["b", "a", "c"], 2), vec!["b", "a"]);
}

#[test]
fn drop_resolves_to_free_cell() {
    use super::edit_mode::drop_cell;
    let others = vec![spec("a", WidgetSize::M, 0, 0)];
    // Dropping an S widget right on top of "a" slides it to the nearest free cell.
    let (c, r) = drop_cell(30.0, 30.0, WidgetSize::S, (1440.0, 900.0), &others, (15, 9)).unwrap();
    let probe = spec("p", WidgetSize::S, c, r);
    assert!(!super::grid::overlaps(&probe, &others[0]));
    assert!(c <= 4 && r <= 2, "should stay near the drop point, got ({c},{r})");
    // A free spot is taken as-is.
    let (x, y, _, _) = super::grid::cell_rect(8, 3, WidgetSize::S);
    assert_eq!(drop_cell(x, y, WidgetSize::S, (1440.0, 900.0), &others, (15, 9)), Some((8, 3)));
}

#[test]
fn widget_commands_are_in_catalog() {
    use serde_json::json;
    assert!(orbis_deck::validate_command_call("widgets.edit", &json!({})).is_ok());
    assert!(orbis_deck::validate_command_call("widgets.add", &json!({ "kind": "vu" })).is_ok());
    assert!(orbis_deck::validate_command_call("widgets.skin", &json!({ "skin": "neon" })).is_ok());
    assert!(orbis_deck::validate_command_call("widgets.nope", &json!({})).is_err());
}

#[test]
fn tile_press_without_movement_is_a_click() {
    use super::edit_mode::is_click;
    assert!(is_click((500.0, 820.0), (500.0, 820.0)));
    assert!(is_click((500.0, 820.0), (502.0, 821.0)));
    assert!(!is_click((500.0, 820.0), (540.0, 600.0)));
}

#[test]
fn fallback_on_full_grid_stays_on_screen() {
    let mut f = WidgetsFile::default();
    // Main grid 4x2 is filled by one M widget; a widget from a big external display saved at (30, 12).
    f.displays.insert("MAIN".into(), vec![spec("m", WidgetSize::M, 0, 0)]);
    f.displays.insert("GONE".into(), vec![spec("g", WidgetSize::S, 30, 12)]);
    let placed = placement(&f, &["MAIN".to_string()], "MAIN", 4, 2);
    let g = &placed.iter().find(|(_, s)| s.id == "g").unwrap().1;
    assert!(g.col + 2 <= 4 && g.row + 2 <= 2, "fallback left the screen: ({}, {})", g.col, g.row);
    // A widget on a live display that shrank is pulled back inside too.
    let mut f2 = WidgetsFile::default();
    f2.displays.insert("MAIN".into(), vec![spec("x", WidgetSize::L, 20, 10)]);
    let p2 = placement(&f2, &["MAIN".to_string()], "MAIN", 15, 9);
    assert_eq!((p2[0].1.col, p2[0].1.row), (11, 5));
}

#[test]
fn resize_on_wide_screen_keeps_its_place() {
    use super::grid::resize_slot;
    // Column 20 only exists on the wide external screen; a 15-column laptop grid would pull it left.
    assert_eq!(resize_slot(&[], WidgetSize::L, (20, 1), (2560.0, 1440.0)), Some((20, 1)));
    // A neighbour in the way still pushes it to the nearest free cell on that screen.
    let others = vec![spec("n", WidgetSize::S, 24, 1)];
    let (c, _) = resize_slot(&others, WidgetSize::L, (22, 1), (2560.0, 1440.0)).unwrap();
    assert!(c + 4 <= 24 || c >= 26, "overlaps neighbour at col {c}");
}
