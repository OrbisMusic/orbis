use crate::assets::icon_svg;
use crate::i18n::repeat_toast;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::wave_canvas::render_waveform_seekbar;
use gpui::{Context, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::{RepeatMode, format_clock};

pub(super) fn render_transport(
    app: &OrbisApp,
    p: Palette,
    compact: bool,
    z: f32,
    is_live: bool,
    cx: &mut Context<OrbisApp>,
) -> gpui::Div {
    let icon_btn = |id: &'static str,
                    ico: &'static str,
                    active: bool,
                    on_press: fn(&mut OrbisApp),
                    cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .size(p.px(if compact { 29.0 } else { 31.0 }))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(
                ico,
                15.0 * z,
                if active { p.accent } else { p.subtle },
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(p.px(if compact { 8.0 } else { 10.0 }))
        .child(icon_btn(
            "btn-shuffle",
            "shuffle",
            app.session.shuffle,
            OrbisApp::toggle_shuffle,
            cx,
        ))
        .child(icon_btn(
            "btn-prev",
            "prev-fill",
            false,
            |a| a.move_track(-1, false),
            cx,
        ))
        .child(
            div()
                .id("btn-play-toggle")
                .size(p.px(if compact { 34.0 } else { 38.0 }))
                .rounded(p.r(999.0))
                .bg(p.play_btn_bg)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.accent))
                .child(play_pause_icon(
                    "player-play-morph",
                    is_live,
                    (if compact { 16.5 } else { 18.5 }) * z,
                    p.play_btn_ink,
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.toggle_play();
                    cx.notify();
                })),
        )
        .child(icon_btn(
            "btn-next",
            "next-fill",
            false,
            |a| a.move_track(1, false),
            cx,
        ))
        .child(icon_btn(
            "btn-repeat",
            if app.session.repeat == RepeatMode::One {
                "repeat-1"
            } else {
                "repeat"
            },
            app.session.repeat != RepeatMode::Off,
            |a| {
                a.session.repeat = a.session.repeat.next();
                let lbl = repeat_toast(a.session.locale, a.session.repeat);
                a.persist();
                a.notify_toast(lbl);
            },
            cx,
        ))
}

pub(super) fn render_seek_row(
    app: &OrbisApp,
    p: Palette,
    wave: Vec<u8>,
    duration: f64,
    progress: f32,
    mono: gpui::SharedString,
    cx: &mut Context<OrbisApp>,
) -> gpui::Div {
    div()
        .flex_1()
        .min_w(p.px(0.0))
        .w_full()
        .h(p.px(22.0))
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(
            div()
                .flex_shrink_0()
                .font_family(mono.clone())
                .text_size(p.text(10.8))
                .text_color(p.muted)
                .child(format_clock(app.session.elapsed)),
        )
        .child(render_waveform_seekbar(wave, progress, p, cx))
        .child(
            div()
                .flex_shrink_0()
                .font_family(mono.clone())
                .text_size(p.text(10.8))
                .text_color(p.muted)
                .child(format_clock(duration)),
        )
}
