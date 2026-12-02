use crate::assets::icon_svg;
use crate::i18n::{repeat_toast, t};
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::wave_canvas::render_waveform_seekbar;
use gpui::{Context, Div, FontWeight, InteractiveElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*, transparent_black};
use orbis_types::{RepeatMode, format_clock};

pub(super) fn render_transport(app: &OrbisApp, is_live: bool, compact: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Div {
    let loc = app.session.locale;
    let icon_btn = |id: &'static str, ico: &'static str, active: bool, on_press: fn(&mut OrbisApp), cx: &mut Context<'_, OrbisApp>| {
        div()
            .id(id)
            .size(p.px(if compact { 29.0 } else { 31.0 }))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 15.0 * p.m.zoom, if active { p.accent } else { p.subtle }))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    // Shuffle/repeat are modes, so "on" must be unmistakable: tinted fill, accent ring and accent icon.
    // "Off" stays a plain muted icon. `badge` marks a sub-mode (repeat one track).
    let toggle_btn =
        |id: &'static str, active: bool, ico: &'static str, badge: Option<&'static str>, on_press: fn(&mut OrbisApp), cx: &mut Context<'_, OrbisApp>| {
            div()
                .id(id)
                .relative()
                .size(p.px(if compact { 29.0 } else { 31.0 }))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .border(p.bw())
                .map(|el| {
                    if active {
                        el.bg(Rgba { a: 0.22, ..p.accent }).border_color(Rgba { a: 0.6, ..p.accent })
                    } else {
                        el.border_color(transparent_black()).hover(|s| s.bg(p.active_glass))
                    }
                })
                .child(icon_svg(ico, 15.0 * p.m.zoom, if active { p.accent } else { p.muted }))
                .when_some(badge, |el, b| {
                    el.child(
                        div()
                            .absolute()
                            .top(p.px(-3.0))
                            .right(p.px(-3.0))
                            .size(p.px(13.0))
                            .rounded(p.r(999.0))
                            .bg(p.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(p.text(8.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.primary_ink)
                            .child(b),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_press(this);
                    cx.notify();
                }))
        };

    let repeat = app.session.repeat;
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(p.px(if compact { 8.0 } else { 10.0 }))
        .child(toggle_btn("btn-shuffle", app.session.shuffle, "shuffle", None, OrbisApp::toggle_shuffle, cx).icon_tip(t(loc, "genres.shuffle"), p))
        .child(icon_btn("btn-prev", "prev-fill", false, |a| a.move_track(-1, false), cx).icon_tip(t(loc, "tip.previous"), p))
        .child(
            div()
                .id("btn-play-toggle")
                .icon_tip(t(loc, if is_live { "hero.pause" } else { "track.play" }), p)
                .size(p.px(if compact { 34.0 } else { 38.0 }))
                .rounded(p.r(999.0))
                .bg(p.play_btn_bg)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.accent))
                .child(play_pause_icon("player-play-morph", is_live, if compact { 16.5 } else { 18.5 }, p.play_btn_ink))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_play();
                    cx.notify();
                })),
        )
        .child(icon_btn("btn-next", "next-fill", false, |a| a.move_track(1, false), cx).icon_tip(t(loc, "tip.next"), p))
        .child(
            toggle_btn(
                "btn-repeat",
                repeat != RepeatMode::Off,
                "repeat",
                (repeat == RepeatMode::One).then_some("1"),
                |a| {
                    a.session.repeat = a.session.repeat.next();
                    let lbl = repeat_toast(a.session.locale, a.session.repeat);
                    a.persist();
                    a.notify_toast(lbl);
                },
                cx,
            )
            .icon_tip(t(loc, "tip.repeat"), p),
        )
}

pub(super) fn render_seek_row(app: &OrbisApp, duration: f64, progress: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Div {
    // Both clocks get a fixed width sized to the duration label, so the waveform never shifts as time ticks.
    let dur_label = format_clock(duration);
    let clock_w = dur_label.len().max(4) as f32 * 7.0;
    div()
        .flex_1()
        .min_w(p.px(0.0))
        .w_full()
        .h(p.px(30.0))
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(div().w(p.px(clock_w)).flex_shrink_0().flex().justify_end().text_size(p.text(10.8)).text_color(p.muted).child(format_clock(app.session.elapsed)))
        .child(render_waveform_seekbar(app.current_wave().to_vec(), progress, p, cx))
        .child(div().w(p.px(clock_w)).flex_shrink_0().text_size(p.text(10.8)).text_color(p.muted).child(dur_label))
}
