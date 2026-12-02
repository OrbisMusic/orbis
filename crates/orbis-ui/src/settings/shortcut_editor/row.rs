use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::shortcuts::{Shortcut, glyphs};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement,
    Styled, div, prelude::*,
};
use std::time::Duration;

pub(super) fn shortcut_row(app: &OrbisApp, s: &'static Shortcut, is_last: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let recording = app.shortcut_rec == Some(s.id);
    let custom = app.shell.settings.shortcuts.contains_key(s.id);
    let chord = app.shortcut_chord(s.id);
    let id = s.id;

    let sub: Option<(String, Rgba)> = if recording {
        Some(match &app.shortcut_rec_error {
            Some(err) => (err.clone(), p.danger),
            None => (t(loc, "shortcuts.rec_hint").to_string(), p.muted),
        })
    } else {
        None
    };

    let caps: AnyElement = if recording {
        let held = held_glyphs(app.held_mods);
        let pulse = div().w(p.px(1.5)).h(p.px(14.0)).bg(p.accent).with_animation(
            SharedString::from(format!("sc-caret-{id}")),
            Animation::new(Duration::from_millis(1000)).repeat(),
            |el, t| el.opacity(if t < 0.5 { 1.0 } else { 0.15 }),
        );
        div()
            .flex()
            .items_center()
            .gap(p.px(4.0))
            .children(held.into_iter().map(|g| keycap(g, true, p)))
            .when(app.held_mods == gpui::Modifiers::default(), |el| {
                el.child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "shortcuts.rec_prompt")))
            })
            .child(pulse)
            .into_any_element()
    } else if let Some(c) = &chord {
        div().flex().items_center().gap(p.px(4.0)).children(glyphs(c).into_iter().map(|g| keycap(g, false, p))).into_any_element()
    } else {
        div().text_size(p.text(12.0)).text_color(p.dim).child(t(loc, "shortcuts.none")).into_any_element()
    };

    let field = div()
        .id(SharedString::from(format!("sc-field-{id}")))
        .min_w(p.px(112.0))
        .h(p.px(34.0))
        .px(p.px(8.0))
        .rounded(p.r(9.0))
        .flex()
        .items_center()
        .justify_end()
        .border(p.bw())
        .cursor_pointer()
        .when(recording, |el| el.bg(Rgba { a: 0.10, ..p.accent }).border_color(if app.shortcut_rec_error.is_some() { p.danger } else { p.accent }))
        .when(!recording, |el| el.border_color(gpui::transparent_black()).hover(|s| s.bg(p.active_glass).border_color(p.edge)))
        .child(caps)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.start_shortcut_recording(id);
            this.invalidate_each(Dirty::settings(), cx);
        }));

    let reset = div().id(SharedString::from(format!("sc-reset-{id}"))).size(p.px(26.0)).rounded(p.r(7.0)).flex().items_center().justify_center().when(
        custom && !recording,
        |el| {
            el.cursor_pointer().hover(|s| s.bg(p.active_glass)).child(icon_svg("undo-2", 13.0 * p.m.zoom, p.subtle)).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.set_shortcut(id, None);
                    this.invalidate_each(crate::region_views::Dirty::settings(), cx);
                },
            ))
        },
    );

    div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(8.0))
        .when(!is_last, |el| el.border_b(p.bw()).border_color(p.row_border))
        .when(recording, |el| el.bg(p.active_glass))
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .child(div().text_size(p.text(13.4)).text_color(p.ink).truncate().child(app.shortcut_label(s)))
                        .when(custom, |el| el.child(div().size(p.px(6.0)).rounded(p.r(999.0)).bg(p.accent))),
                )
                .when_some(sub, |el, (text, color)| el.child(div().text_size(p.text(11.6)).text_color(color).child(text))),
        )
        .child(reset)
        .child(field)
        .into_any_element()
}

fn held_glyphs(m: gpui::Modifiers) -> Vec<String> {
    [(m.control, "⌃"), (m.alt, "⌥"), (m.shift, "⇧"), (m.platform, "⌘")].into_iter().filter(|(on, _)| *on).map(|(_, g)| g.to_string()).collect()
}

/// One key on a keyboard: raised face, heavier bottom edge.
pub(crate) fn keycap(glyph: impl Into<SharedString>, live: bool, p: Palette) -> AnyElement {
    let glyph = glyph.into();
    let wide = glyph.chars().count() > 1;
    div()
        .h(p.px(22.0))
        .min_w(p.px(22.0))
        .when(wide, |el| el.px(p.px(6.0)))
        .rounded(p.r(5.0))
        .bg(if live { Rgba { a: 0.18, ..p.accent } } else { p.raised })
        .border(p.bw())
        .border_b(p.px(2.0))
        .border_color(if live { p.accent } else { p.edge })
        .flex()
        .items_center()
        .justify_center()
        .text_size(p.text(11.8))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if live { p.accent } else { p.ink })
        .child(glyph)
        .into_any_element()
}
