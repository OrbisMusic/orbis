use crate::desktop_widgets::gallery::kind_label_key;
use crate::desktop_widgets::kinds::WidgetCtx;
use crate::desktop_widgets::model::{WidgetKind, WidgetSize, WidgetSkin, WidgetSpec};
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, Window, div, px, rgb,
};

fn chip(id: impl Into<gpui::ElementId>, label: &str, on: bool, ctx: &WidgetCtx<'_>, act: impl Fn(&mut OrbisApp) + 'static) -> AnyElement {
    let k = ctx.ink;
    div()
        .id(id.into())
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .bg(if on { k.ink } else { k.track })
        .text_color(if on { Rgba { a: 1.0, ..invert(k.ink) } } else { k.ink })
        .cursor_pointer()
        .on_click(ctx.act(act))
        .child(label.to_string())
        .into_any_element()
}

fn invert(c: Rgba) -> Rgba {
    if c.r + c.g + c.b > 1.5 { rgb(0x111114) } else { rgb(0xffffff) }
}

fn row(label: &str, ctx: &WidgetCtx<'_>, chips: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().text_size(px(9.5)).text_color(ctx.ink.subtle).child(label.to_string()))
        .child(div().flex().flex_wrap().gap(px(4.0)).children(chips))
        .into_any_element()
}

/// Settings side of the card.
pub(super) fn render_back(ctx: &WidgetCtx<'_>, unflip: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static) -> AnyElement {
    let loc = ctx.app.session.locale;
    let id = ctx.spec.id.clone();
    let set = move |f: fn(&mut WidgetSpec, &str), v: &'static str| {
        let id = id.clone();
        move |app: &mut OrbisApp| {
            app.desktop_widgets.update(&id, |s| f(s, v));
            app.request_widget_sync();
        }
    };
    let size_chips = [(WidgetSize::S, "S"), (WidgetSize::M, "M"), (WidgetSize::L, "L")]
        .into_iter()
        .map(|(sz, l)| {
            let id = ctx.spec.id.clone();
            chip(gpui::SharedString::from(format!("sz-{l}")), l, ctx.spec.size == sz, ctx, move |app| {
                app.resize_widget(&id, sz);
            })
        })
        .collect();
    let skin_chips = [("auto", "widgets.skin_auto"), ("glass", "widgets.skin_glass"), ("analog", "widgets.skin_analog"), ("neon", "widgets.skin_neon")]
        .into_iter()
        .map(|(slug, key)| {
            let on = ctx.spec.skin.map_or(slug == "auto", |s| WidgetSkin::from_slug(slug) == Some(s));
            chip(gpui::SharedString::from(format!("sk-{slug}")), t(loc, key), on, ctx, set(|s, v| s.skin = WidgetSkin::from_slug(v), slug))
        })
        .collect();
    let opt_row = match ctx.spec.kind {
        WidgetKind::Spectrum => Some(("mode", [("spectrum", "widgets.mode_spectrum"), ("waveform", "widgets.mode_waveform")], "spectrum")),
        WidgetKind::AlbumWall => Some(("source", [("recent", "widgets.source_recent"), ("favorites", "widgets.source_favorites")], "recent")),
        _ => None,
    };
    let opt_el = opt_row.map(|(key, vals, dflt)| {
        let cur = ctx.opt(key).unwrap_or(dflt).to_string();
        let chips = vals
            .into_iter()
            .map(|(v, k)| {
                let id = ctx.spec.id.clone();
                chip(gpui::SharedString::from(format!("op-{v}")), t(loc, k), cur == v, ctx, move |app| {
                    app.desktop_widgets.update(&id, |s| {
                        s.opts.insert(key.to_string(), v.to_string());
                    });
                })
            })
            .collect();
        row(t(loc, "widgets.option"), ctx, chips)
    });
    let rid = ctx.spec.id.clone();
    div()
        .id("widget-back")
        .size_full()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_color(ctx.ink.ink)
        .on_mouse_down(MouseButton::Right, unflip)
        .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, kind_label_key(ctx.spec.kind))))
        .child(row(t(loc, "widgets.size"), ctx, size_chips))
        .child(row(t(loc, "widgets.skin"), ctx, skin_chips))
        .children(opt_el)
        .child(div().flex().gap(px(6.0)).mt_auto().child(chip("edit", t(loc, "widgets.edit"), false, ctx, |app| app.enter_widget_edit())).child(chip(
            "remove",
            t(loc, "widgets.remove"),
            false,
            ctx,
            move |app| {
                app.desktop_widgets.remove(&rid);
                app.request_widget_sync();
            },
        )))
        .into_any_element()
}
