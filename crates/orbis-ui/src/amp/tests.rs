//! Hit-testing against the drawings, slider maths, and the skin switched on in a headless app.
#![allow(clippy::unwrap_used)]

use super::art::Art;
use super::float::{self, Float, Op};
use super::float_art::Sprite;
use super::{Skin, cobalt, eq_win, float_paint, lib_win, list_win, main_win};
use crate::region_views::Dirty;
use crate::state::ActiveNav;
use crate::state::test_boot::{headless, settle};
use gpui::TestAppContext;
use orbis_deck::{LayoutTree, shipped_bytes, studio_reference_layout_v2};

fn inside_window(a: &Art, w: i32, h: i32) {
    assert!(!a.0.is_empty());
    let out: Vec<_> = a.0.iter().filter(|r| r.x < 0 || r.y < 0 || r.x + r.w > w || r.y + r.h > h).collect();
    assert!(out.is_empty(), "drawn outside {w}x{h}: {out:?}");
}

/// The same for a skin made of pictures; every one it asks for must be one that is rasterised.
fn floats_inside(skin: Skin, f: &Float, w: i32, h: i32) {
    assert!(!f.0.is_empty());
    let all = Sprite::all(skin);
    for op in &f.0 {
        let ([x, y, aw, ah], sprite) = match op {
            Op::Sprite(s, a) | Op::Tile(s, a) => (*a, Some(s)),
            Op::Box { area, .. } => (*area, None),
            Op::Text(t) => ([t.x, t.y, 0.0, 0.0], None),
            Op::Curve(p, ..) => {
                assert!(p.iter().all(|(x, y)| (0.0..=w as f32).contains(x) && (0.0..=h as f32).contains(y)));
                continue;
            }
        };
        assert!(sprite.is_none_or(|s| all.contains(s)), "never rasterised: {sprite:?}");
        // The lamp's glow and the round buttons may fade out over the edge by a pixel or two.
        assert!(x >= -2.0 && y >= -2.0 && x + aw.max(0.0) <= w as f32 + 2.0 && y + ah <= h as f32 + 2.0, "drawn outside {w}x{h}: {op:?}");
    }
}

#[test]
fn every_window_draws_inside_its_frame() {
    let full = main_win::View {
        transport: main_win::Transport::Playing,
        secs: 5999.0,
        countdown: true,
        title: main_win::marquee(&"W".repeat(80), 7, 30),
        kbps: Some(9216),
        khz: Some(192),
        bars: [main_win::LEVELS; main_win::BARS],
        peaks: [main_win::LEVELS; main_win::BARS],
        volume: 100,
        seek: Some(1.0),
        repeat: true,
        repeat_one: true,
        ..Default::default()
    };
    let strip = main_win::View { shade: true, ..full.clone() };
    inside_window(&main_win::draw(&full), main_win::W, main_win::H);
    inside_window(&main_win::draw(&strip), main_win::W, main_win::SHADE_H);
    for (skin, draw) in [(Skin::Float, float::main as fn(&main_win::View) -> Float), (Skin::Cobalt, cobalt::main)] {
        floats_inside(skin, &draw(&full), main_win::W, main_win::H);
        floats_inside(skin, &draw(&main_win::View { pixel: true, ..full.clone() }), main_win::W, main_win::H);
        floats_inside(skin, &draw(&strip), main_win::W, main_win::SHADE_H);
    }
    let bands = (0..10).map(|i| (f64::from(20 << i), if i % 2 == 0 { 15.0 } else { -15.0 })).collect();
    let eq = eq_win::View { on: true, preamp: -24.0, bands, ..Default::default() };
    inside_window(&eq_win::draw(&eq), main_win::W, main_win::H);
    floats_inside(Skin::Float, &float::eq(&eq), main_win::W, main_win::H);
    floats_inside(Skin::Cobalt, &cobalt::eq(&eq), main_win::W, main_win::H);
    for menu in [list_win::Menu::Add, list_win::Menu::Rem, list_win::Menu::List] {
        let geo = list_win::Geometry { w: 275, h: 116, len: 1_000_000, top: 999_999, menu: Some(menu), ..Default::default() };
        let v = list_win::View { geo, ..Default::default() };
        inside_window(&list_win::draw(&v), 275, 116);
        inside_window(&list_win::draw_menu(&v), 275, 116);
        for (skin, f) in [(Skin::Float, [float::list(&v), float::list_menu(&v)]), (Skin::Cobalt, [cobalt::list(&v), cobalt::list_menu(&v)])] {
            f.iter().for_each(|f| floats_inside(skin, f, 275, 116));
        }
    }
    for (w, h) in [(lib_win::MIN_W, lib_win::MIN_H), (550, 348), (1165, 860)] {
        let g = lib_win::Geometry { w, h, len: [9, 1_000_000, 50, 1_000_000], top: [0; 4] };
        inside_window(&lib_win::draw(&g, true, None), w, h);
        floats_inside(Skin::Float, &float::library(&g, None), w, h);
        floats_inside(Skin::Cobalt, &cobalt::library(&g, None), w, h);
    }
}

#[test]
fn sliders_reach_both_ends_and_rest_on_zero() {
    assert_eq!((main_win::volume_at(0), main_win::volume_at(141), main_win::volume_at(300)), (0, 50, 100));
    assert_eq!((main_win::seek_at(0, false), main_win::seek_at(264, false)), (0.0, 1.0));
    assert_eq!((eq_win::gain_at(0), eq_win::gain_at(69), eq_win::gain_at(200)), (12.0, 0.0, -12.0));
    assert_eq!((eq_win::freq_label(31.0), eq_win::freq_label(1000.0), eq_win::freq_label(2500.0)), ("31".into(), "1K".into(), "2.5K".into()));
}

#[test]
fn the_playlist_hits_rows_menus_and_corner() {
    use list_win::{Geometry, Hit, Item, Menu, snap_size};
    let g = Geometry { w: 275, h: 232, len: 3, ..Default::default() };
    assert_eq!((g.hit(20, 21), g.hit(20, 20 + 13 * 2), g.hit(20, 120)), (Some(Hit::Row(0)), Some(Hit::Row(2)), Some(Hit::Blank)));
    assert_eq!((g.hit(50, 205), g.hit(270, 228)), (Some(Hit::Menu(Menu::Rem)), Some(Hit::Grip)));
    let open = Geometry { menu: Some(Menu::Rem), ..g };
    assert_eq!((open.hit(50, 170), open.hit(50, 205)), (Some(Hit::Item(Item::RemoveAll)), Some(Hit::Item(Item::RemoveSelected))));
    let arrows = Geometry { float: true, ..g };
    assert_eq!((g.hit(264, 198), arrows.hit(264, 198), arrows.hit(264, 206)), (None, Some(Hit::Step(false)), Some(Hit::Step(true))));
    // Float's round buttons sit in the middle of the foot, lower than Classic's.
    assert_eq!((g.hit(25, 222), arrows.hit(25, 222), arrows.hit(25, 204)), (None, Some(Hit::Menu(Menu::Add)), None));
    let long = Geometry { len: 1_000_000, ..g };
    assert_eq!((long.top_at(0), long.top_at(300)), (0, long.max_top()));
    assert_eq!((snap_size(0, 0), snap_size(290, 131)), ((275, 116), (300, 145)));
}

#[test]
fn the_library_hits_panes_columns_and_buttons() {
    use lib_win::{Geometry, Hit, Pane};
    let g = Geometry { w: 900, h: 600, top: [0, 10, 0, 0], len: [4, 500, 20, 2] };
    let [x, y, w, _] = g.body(Pane::Artists);
    assert_eq!(g.hit(x + 5, y + 1), Some(Hit::Row(Pane::Artists, 10)));
    assert_eq!(g.hit(x + w + 2, y + 1), Some(Hit::Scroll(Pane::Artists)));
    let [x, y, ..] = g.body(Pane::Tracks);
    assert_eq!((g.hit(x + 5, y - 5), g.hit(x + 5, y + 40)), (Some(Hit::Head(0)), None));
    assert_eq!((g.hit(895, 5), g.hit(400, 5), g.hit(895, 595)), (Some(Hit::Close), Some(Hit::Title), Some(Hit::Grip)));
    // As low as the main window there is room for the tree and one track, and no artists or albums.
    let low = Geometry { w: lib_win::MIN_W, h: lib_win::MIN_H, ..g };
    assert_eq!(Pane::ALL.map(|p| low.rows(p)), [4, 0, 0, 1]);
}

#[test]
fn a_long_title_scrolls_and_a_short_one_stands_still() {
    assert_eq!(main_win::marquee("short", 9, 30), "short");
    let long = "a".repeat(40);
    assert!(main_win::marquee(&long, 40, 30).starts_with("  ***  a"));
}

#[gpui::test]
fn the_skin_opens_its_windows_with_the_layout_and_closes_them_after(cx: &mut TestAppContext) {
    let (window, core) = headless(cx);
    let layout = |cx: &mut TestAppContext, l: LayoutTree| {
        window
            .update(cx, |app, _, cx| {
                app.shell.workspace.layout = l;
                app.invalidate(Dirty::All, cx);
            })
            .unwrap();
        settle(cx, &core);
    };
    window.update(cx, |app, _, _| app.open_settings()).unwrap();
    layout(cx, serde_json::from_slice(shipped_bytes("layouts/classic-amp.json").unwrap()).unwrap());
    assert_eq!(cx.windows().len(), 4);
    let numbers = window.update(cx, |app, _, _| app.amp.numbers).unwrap();
    assert!(numbers.iter().all(|n| *n != 0), "a window the skin cannot find is neither placed nor hidden: {numbers:?}");
    let nav = window.update(cx, |app, _, _| app.nav.clone()).unwrap();
    assert_eq!(nav, ActiveNav::Home, "Settings closes with the hidden library, so the bolt opens the library itself");
    let songs = |cx: &mut TestAppContext| window.update(cx, |app, _, _| (app.amp.views.len(), app.pages.tracks.total())).unwrap();
    assert_eq!(songs(cx), (3, Some(200)), "three small windows, and the library lists every track");
    window
        .update(cx, |app, _, cx| {
            app.amp.library.typing = true;
            app.active_text_buf().expect("the search box has the keys").push_str("zzz no such song");
            app.on_text_field_edited(cx);
            app.repaint_text_field(cx);
        })
        .unwrap();
    settle(cx, &core);
    assert_eq!(songs(cx).1, Some(0));
    // The other skin takes over the open windows.
    layout(cx, serde_json::from_slice(shipped_bytes("layouts/float-amp.json").unwrap()).unwrap());
    let (skin, pictures, same) = window.update(cx, |app, _, _| (app.amp.skin, app.amp.pictures().map(|s| s.len()), app.amp.numbers == numbers)).unwrap();
    assert_eq!((skin, pictures, same, cx.windows().len()), (Skin::Float, Some(Sprite::all(Skin::Float).len()), true, 4));
    layout(cx, serde_json::from_slice(shipped_bytes("layouts/cobalt-amp.json").unwrap()).unwrap());
    let (skin, pictures) = window.update(cx, |app, _, _| (app.amp.skin, app.amp.pictures().map(|s| s.len()))).unwrap();
    assert_eq!((skin, pictures, cx.windows().len()), (Skin::Cobalt, Some(Sprite::all(Skin::Cobalt).len()), 4));
    // The mini player takes the skin's place, and the skin comes back after it.
    let mini = |cx: &mut TestAppContext| (window.update(cx, |app, _, _| app.mini_player.active).unwrap(), cx.windows().len());
    layout(cx, serde_json::from_slice(shipped_bytes("layouts/steel-amp.json").unwrap()).unwrap());
    assert_eq!(mini(cx), (true, 1));
    layout(cx, serde_json::from_slice(shipped_bytes("layouts/float-amp.json").unwrap()).unwrap());
    assert_eq!(mini(cx), (false, 4));
    layout(cx, studio_reference_layout_v2());
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn the_float_pictures_keep_their_colours_and_cut_outs(cx: &mut TestAppContext) {
    let svg = cx.update(|cx| cx.svg_renderer());
    let sprites = float_paint::rasterize(Skin::Float, |i| i.to_image_data(svg.clone()));
    let main = &sprites[&Sprite::Main];
    let (size, px) = (main.size(0), main.as_bytes(0).unwrap());
    assert_eq!((size.width.0, size.height.0), (1100, 464), "four pixels per skin pixel");
    let at = |x: usize, y: usize| &px[(y * 4 * 1100 + x * 4) * 4..][..4];
    assert_eq!((at(0, 0)[3], at(60, 8)[3], at(137, 82)[3]), (0, 0, 0), "the corner and the slits show the desktop");
    let [b, g, r, a] = at(60, 40) else { unreachable!() };
    assert!(*a == 255 && b > r && b > g && *b < 80, "the display is dark blue: {:?}", at(60, 40));
}
