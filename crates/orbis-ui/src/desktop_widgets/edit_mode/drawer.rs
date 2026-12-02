use super::DragSource;
use crate::assets::icon_svg;
use crate::desktop_widgets::gallery::{Category, category, kind_label_key};
use crate::desktop_widgets::grid::{CELL, GAP, MARGIN, TOP_INSET, grid_dims, size_px};
use crate::desktop_widgets::model::{WidgetKind, WidgetSkin};
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, canvas, div, ease_out_quint, fill, point, px, rgb, size,
};
use std::time::Duration;

pub(super) fn done(app: &Entity<OrbisApp>, cx: &mut App) {
    app.update(cx, |a, cx| {
        a.exit_widget_edit();
        a.apply_widget_edit(cx);
    });
}

pub(super) fn dot_grid(w: f32, h: f32, dot: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let (cols, rows) = grid_dims(w, h - TOP_INSET);
            let (ox, oy) = (f32::from(b.origin.x), f32::from(b.origin.y));
            for c in 0..=cols {
                for r in 0..=rows {
                    let x = ox + MARGIN + c as f32 * (CELL + GAP) - GAP * 0.5;
                    let y = oy + TOP_INSET + MARGIN + r as f32 * (CELL + GAP) - GAP * 0.5;
                    window.paint_quad(fill(Bounds { origin: point(px(x - 1.5), px(y - 1.5)), size: size(px(3.0), px(3.0)) }, dot).corner_radii(px(1.5)));
                }
            }
        },
    )
    .size_full()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_drawer(
    handle: &Entity<OrbisApp>,
    display: &str,
    cat: Category,
    set_skin: Option<WidgetSkin>,
    w: f32,
    light: bool,
    ink: Rgba,
    panel: Rgba,
    loc: orbis_types::LocaleId,
) -> AnyElement {
    let pill = |id: &'static str, label: &str, on: bool| {
        div()
            .id(id)
            .px(px(12.0))
            .py(px(5.0))
            .rounded(px(99.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .bg(if on { ink } else { Rgba { a: 0.10, ..ink } })
            .text_color(if on { if light { rgb(0xffffff) } else { rgb(0x111114) } } else { ink })
            .child(label.to_string())
    };
    let cats = [
        (Category::All, "cat-all", "widgets.cat_all"),
        (Category::Playback, "cat-play", "widgets.cat_playback"),
        (Category::Meters, "cat-meter", "widgets.cat_meters"),
        (Category::Library, "cat-lib", "widgets.cat_library"),
    ]
    .into_iter()
    .map(|(c, id, key)| {
        let h2 = handle.clone();
        pill(id, t(loc, key), c == cat).on_click(move |_, _, cx| {
            h2.update(cx, |a, cx| {
                if let Some(e) = a.desktop_widgets.edit.as_mut() {
                    e.category = c;
                }
                cx.notify();
            })
        })
    });
    let skins = [
        (None, "sk-auto", "widgets.skin_auto"),
        (Some(WidgetSkin::Glass), "sk-glass", "widgets.skin_glass"),
        (Some(WidgetSkin::Analog), "sk-analog", "widgets.skin_analog"),
        (Some(WidgetSkin::Neon), "sk-neon", "widgets.skin_neon"),
    ]
    .into_iter()
    .map(|(s, id, key)| {
        let h2 = handle.clone();
        pill(id, t(loc, key), s == set_skin).on_click(move |_, _, cx| {
            h2.update(cx, |a, cx| {
                a.desktop_widgets.file.skin = s;
                a.desktop_widgets.save();
                cx.notify();
            })
        })
    });
    let tiles = WidgetKind::ALL.into_iter().filter(|k| cat == Category::All || category(*k) == cat).map(|k| {
        let (h2, d2) = (handle.clone(), display.to_string());
        div()
            .id(SharedString::from(format!("tile-{}", k.slug())))
            .w(px(112.0))
            .h(px(84.0))
            .flex_shrink_0()
            .rounded(px(16.0))
            .cursor_grab()
            .bg(Rgba { a: 0.08, ..ink })
            .border_1()
            .border_color(Rgba { a: 0.16, ..ink })
            .hover(|s| s.bg(Rgba { a: 0.14, ..ink }))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .child(icon_svg(tile_icon(k), 22.0, ink))
            .child(div().text_size(px(11.0)).text_color(ink).child(t(loc, kind_label_key(k))))
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, _, cx| {
                let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                let size = super::default_size(k);
                let (cw, ch) = size_px(size);
                h2.update(cx, |a, cx| {
                    a.begin_widget_drag(DragSource::New(k), d2.clone(), size, (cw * 0.5, ch * 0.5), (x, y));
                    cx.notify();
                });
            })
    });
    div()
        .absolute()
        .left(px(w * 0.5 - 505.0))
        .w(px(1010.0))
        .bottom(px(super::DRAWER_BOTTOM))
        .rounded(px(26.0))
        .bg(panel)
        .border_1()
        .border_color(Rgba { a: 0.14, ..ink })
        .p(px(16.0))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0.0, 0.0, 0.0, 0.35),
            offset: point(px(0.0), px(20.0)),
            blur_radius: px(50.0),
            spread_radius: px(0.0),
        }])
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div().flex().items_center().justify_between().child(div().flex().gap(px(6.0)).children(cats)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().text_size(px(11.0)).text_color(Rgba { a: 0.6, ..ink }).mr(px(4.0)).child(t(loc, "widgets.set_skin")))
                    .children(skins),
            ),
        )
        .child(div().flex().gap(px(10.0)).children(tiles))
        .with_animation("drawer-in", Animation::new(Duration::from_millis(280)).with_easing(ease_out_quint()), |el, t| el.mb(px(-140.0 * (1.0 - t))).opacity(t))
        .into_any_element()
}

/// Mouse-up in the overlay: drop a dragged card, or treat a tile press without movement as "add".
pub(super) fn finish_drag_or_quick_add(app: &Entity<OrbisApp>, cx: &mut App) {
    app.update(cx, |a, cx| {
        let quick = a.desktop_widgets.edit.as_ref().and_then(|e| e.drag.as_ref()).and_then(|d| match &d.source {
            DragSource::New(k) => super::is_click(d.start, d.pos).then_some(*k),
            _ => None,
        });
        if let Some(k) = quick {
            if let Some(e) = a.desktop_widgets.edit.as_mut() {
                e.drag = None;
            }
            a.add_widget_quick(k);
        } else {
            a.finish_widget_drag();
        }
        a.flush_widget_sync(cx);
        cx.notify();
    });
}

fn tile_icon(k: WidgetKind) -> &'static str {
    match k {
        WidgetKind::NowPlaying => "disc-3",
        WidgetKind::Vu => "audio-lines",
        WidgetKind::Spectrum => "sliders",
        WidgetKind::UpNext => "list-music",
        WidgetKind::Lyrics => "mic-vocal",
        WidgetKind::Fidelity => "headphones",
        WidgetKind::OrbitRadio => "orbit",
        WidgetKind::AlbumWall => "layers",
    }
}
