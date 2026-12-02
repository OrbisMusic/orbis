use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::i18n::{repeat_toast, tier_badge};
use crate::play_morph::play_pause_icon;
use crate::player_bar_right::render_player_bar_right;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::wave_canvas::render_waveform_seekbar;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*,
    transparent_black,
};
use orbis_types::{RepeatMode, format_clock};

pub fn render_player_bar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let layout = app.layout;
    let compact = layout.player_compact();
    let Some(cur) = app.current_track().cloned() else {
        return div().h(p.px(layout.player_h)).bg(p.player).into_any_element();
    };
    let is_live = app.is_playing();
    let loc = app.session.locale;
    let liked = app.is_liked(&cur.id);
    let has_lyrics = app.current_track_has_lyrics();
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let ledger = app.audio.build_ledger(&cur, &app.session.dsp, app.session.volume_mode, app.session.volume);
    let tier_label = tier_badge(app.session.locale, ledger.derive_tier());
    let cur_id_album = cur.id.clone();
    let cur_id_like = cur.id.clone();
    let cur_id_detail = cur.id.clone();
    let cur_artist = cur.artist.clone();
    let cover = render_track_cover(&cur, p.r(8.0));

    let icon_btn = |id: &'static str, ico: &'static str, active: bool, on_press: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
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
        |id: &'static str, active: bool, ico: &'static str, badge: Option<&'static str>, on_press: fn(&mut OrbisApp), cx: &mut Context<OrbisApp>| {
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
    let transport = div()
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
        );

    // Both clocks get a fixed width sized to the duration label, so the waveform never shifts as time ticks.
    let dur_label = format_clock(cur.duration);
    let clock_w = dur_label.len().max(4) as f32 * 7.0;
    let seek_row = div()
        .flex_1()
        .min_w(p.px(0.0))
        .w_full()
        .h(p.px(30.0))
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(div().w(p.px(clock_w)).flex_shrink_0().flex().justify_end().text_size(p.text(10.8)).text_color(p.muted).child(format_clock(app.session.elapsed)))
        .child(render_waveform_seekbar(app.current_wave().to_vec(), progress, p, cx))
        .child(div().w(p.px(clock_w)).flex_shrink_0().text_size(p.text(10.8)).text_color(p.muted).child(dur_label));

    let left_max: f32 = if layout.win_w >= 1120.0 {
        268.0
    } else if layout.win_w >= 860.0 {
        216.0
    } else {
        184.0
    };
    let text_max = (left_max - if compact { 82.0 } else { 104.0 }).max(74.0);
    let cover_sz = if compact { 42.0 } else { 50.0 };

    div()
        .h(p.px(layout.player_h))
        .w_full()
        .px(p.px(if compact { 16.0 } else { 28.0 }))
        .bg(p.player)
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(if compact { 14.0 } else { 24.0 }))
        // Left: Cover + Track Info + Favorite tight beside info
        .child(
            div()
                .min_w(p.px(0.0))
                .max_w(p.px(left_max))
                .flex()
                .items_center()
                .gap(p.px(if compact { 9.0 } else { 12.0 }))
                .child(
                    div()
                        .id("now-cover-btn")
                        .size(p.px(cover_sz))
                        .rounded(p.r(8.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .cursor_pointer()
                        .flex_shrink_0()
                        .child(cover)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AlbumDetail(cur_id_album.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .max_w(p.px(text_max))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id("now-title-link")
                                .cursor_pointer()
                                .hover(|s| s.text_color(p.accent))
                                .text_size(p.text(if compact { 13.4 } else { 14.4 }))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .truncate()
                                .child(cur.title)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_track_detail(&cur_id_detail, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("now-artist-link")
                                .mt(p.px(2.0))
                                .cursor_pointer()
                                .hover(|s| s.text_color(p.accent))
                                .text_size(p.text(12.0))
                                .text_color(p.muted)
                                .truncate()
                                .child(cur.artist.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_artist_detail(&cur_artist);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .id("now-like-btn")
                        .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_like(&cur_id_like);
                            cx.notify();
                        })),
                ),
        )
        // Center: Transport + Interactive Waveform (1-row wide, 2-row compact)
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .max_w(p.px(780.0))
                .flex()
                .when(compact, |el| el.flex_col().items_center().justify_center().gap(p.px(5.0)))
                .when(!compact, |el| el.items_center().gap(p.px(20.0)))
                .child(transport)
                .child(seek_row),
        )
        .child(render_player_bar_right(app, has_lyrics, ledger.clipped_samples > 0, tier_label, p, cx))
        .into_any_element()
}
