use crate::assets::icon_svg;
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, Window, div, px,
};
use orbis_types::LocaleId;

pub(super) fn render_strip(app: &OrbisApp, handle: &Entity<OrbisApp>, p: Palette, loc: LocaleId) -> Option<gpui::Div> {
    let act = |f: fn(&mut OrbisApp, &mut Context<'_, OrbisApp>)| {
        let h = handle.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            h.update(cx, |a, cx| {
                f(a, cx);
                cx.notify();
            })
        }
    };
    // The now-playing strip tucks under the panel, a little narrower. Live radio wins: it is what you hear.
    let btn = |id: &'static str, icon: &'static str, f: fn(&mut OrbisApp, &mut Context<'_, OrbisApp>)| {
        div()
            .id(id)
            .size(px(28.0))
            .rounded(px(14.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|el| el.bg(p.hover))
            .child(icon_svg(icon, 14.0, p.ink))
            .on_click(act(f))
    };
    let strip_shell = |art: AnyElement, title: String, sub: String| {
        div()
            .mx(px(36.0))
            .h(px(48.0))
            .px(px(16.0))
            .rounded_b(px(14.0))
            .bg(p.surface)
            .border_1()
            .border_t_0()
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().size(px(28.0)).flex_shrink_0().child(art))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .overflow_hidden()
                    .child(div().min_w(px(0.0)).text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(title))
                    .child(div().flex_shrink_0().max_w(px(180.0)).text_size(px(12.0)).text_color(p.muted).truncate().child(sub)),
            )
    };
    let radio = &app.radio_player;
    if let Some(name) = radio.active_name() {
        let art = div()
            .size_full()
            .rounded(px(5.0))
            .bg(Rgba { a: 0.16, ..p.accent })
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("radio", 15.0, p.accent))
            .into_any_element();
        let badge = div()
            .px(px(7.0))
            .py(px(2.0))
            .rounded(px(999.0))
            .bg(p.badge_bg)
            .text_size(px(10.0))
            .font_weight(FontWeight::BOLD)
            .text_color(p.accent)
            .child(t(loc, "radio.on_air"));
        Some(strip_shell(art, name.to_string(), radio.active_meta().unwrap_or("").to_string()).child(badge).child(btn(
            "spot-radio-stop",
            "stop-fill",
            |a, _| a.stop_live_radio(false),
        )))
    } else {
        app.current_track().map(|tr| {
            strip_shell(crate::cover::render_track_cover(tr, px(5.0)), tr.title.clone(), tr.artist.clone())
                .child(btn("spot-prev", "prev-fill", |a, _| a.move_track(-1, false)))
                .child(
                    div()
                        .id("spot-play")
                        .size(px(28.0))
                        .rounded(px(14.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|el| el.bg(p.hover))
                        .child(play_pause_icon("spot-play-morph", app.is_playing(), 14.0, p.ink))
                        .on_click(act(|a, _| a.toggle_play())),
                )
                .child(btn("spot-next", "next-fill", |a, _| a.move_track(1, false)))
        })
    }
}
