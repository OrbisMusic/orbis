use crate::assets::icon_svg;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::wave_canvas::{render_volume_bar, render_waveform_seekbar};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px, rgb,
};
use orbis_types::{RepeatMode, format_clock};
use std::path::Path;
use std::sync::Arc;

pub fn render_player_bar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(cur) = app.current_track().cloned() else {
        return div().h(px(90.0)).bg(p.player).into_any_element();
    };
    let is_live = app.audio.is_playing();
    let liked = app.session.liked.contains(&cur.id);
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let ledger = app.audio.build_ledger(&cur, &app.session.dsp, app.session.volume_mode, app.session.volume);
    let tier_badge = ledger.derive_tier().badge();
    let cover = cur.cover_path.as_deref().map(Arc::<Path>::from);
    let cur_id_album = cur.id.clone();
    let cur_id_like = cur.id.clone();
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };

    let icon_btn = |id: &'static str,
                    ico: &'static str,
                    active: bool,
                    on_press: fn(&mut OrbisApp),
                    cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .size(px(31.0))
            .rounded(px(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_bg))
            .child(icon_svg(ico, 15.5, if active { p.accent } else { p.subtle }))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    div()
        .h(px(92.0))
        .w_full()
        .px(px(28.0))
        .bg(p.player)
        .border_t_1()
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(20.0))
        // Left: Cover + Track Info + Heart
        .child(
            div()
                .w(px(290.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .id("now-cover-btn")
                        .size(px(52.0))
                        .rounded(px(6.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .cursor_pointer()
                        .flex_shrink_0()
                        .when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AlbumDetail(cur_id_album.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(14.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title))
                        .child(div().mt(px(2.0)).text_size(px(12.2)).text_color(p.muted).truncate().child(cur.artist)),
                )
                .child(
                    div()
                        .id("now-like-btn")
                        .size(px(32.0))
                        .rounded(px(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_bg))
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 16.0, if liked { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_like(&cur_id_like);
                            cx.notify();
                        })),
                ),
        )
        // Center: Transport + Interactive Waveform
        .child(
            div()
                .flex_1()
                .max_w(px(620.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(18.0))
                        .child(icon_btn("btn-shuffle", "shuffle", app.session.shuffle, OrbisApp::toggle_shuffle, cx))
                        .child(icon_btn("btn-prev", "prev-fill", false, |a| a.move_track(-1, false), cx))
                        .child(
                            div()
                                .id("btn-play-toggle")
                                .size(px(38.0))
                                .rounded(px(999.0))
                                .bg(rgb(0xede9f3))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.accent))
                                .child(icon_svg(if is_live { "pause-fill" } else { "play-fill" }, 16.0, rgb(0x141219)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_play();
                                    cx.notify();
                                })),
                        )
                        .child(icon_btn("btn-next", "next-fill", false, |a| a.move_track(1, false), cx))
                        .child(icon_btn(
                            "btn-repeat",
                            if app.session.repeat == RepeatMode::One { "repeat-1" } else { "repeat" },
                            app.session.repeat != RepeatMode::Off,
                            |a| {
                                a.session.repeat = a.session.repeat.next();
                                let lbl = a.session.repeat.label();
                                a.persist();
                                a.notify_toast(lbl);
                            },
                            cx,
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().w(px(36.0)).text_size(px(10.8)).text_color(p.muted).child(format_clock(app.session.elapsed)))
                        .child(render_waveform_seekbar(cur.wave, progress, p, cx))
                        .child(div().w(px(36.0)).text_size(px(10.8)).text_color(p.muted).child(format_clock(cur.duration))),
                ),
        )
        // Right: Fidelity Pill + Queue + Mute + Volume
        .child(
            div()
                .w(px(290.0))
                .flex()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .child(
                    div()
                        .id("btn-fidelity-pill")
                        .px(px(9.0))
                        .py(px(4.5))
                        .rounded(px(999.0))
                        .bg(p.badge_bg)
                        .border_1()
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("audio-lines", 12.5, p.accent))
                        .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(tier_badge))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::FidelityLedger);
                            cx.notify();
                        })),
                )
                .child(icon_btn("btn-footer-queue", "list-music", false, |a| a.modal = Some(ModalKind::Queue), cx))
                .child(icon_btn("btn-mute", if eff_vol == 0 { "volume-x" } else { "volume-2" }, false, OrbisApp::toggle_mute, cx))
                .child(render_volume_bar(eff_vol, p, cx)),
        )
        .into_any_element()
}
