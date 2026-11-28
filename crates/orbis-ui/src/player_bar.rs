use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{repeat_toast, tier_badge};
use crate::play_morph::play_pause_icon;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::wave_canvas::render_waveform_seekbar;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{RepeatMode, format_clock};

pub fn render_player_bar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let layout = app.layout;
    let compact = layout.player_compact();
    let hide_badge_text = layout.player_hide_badge_text();
    let Some(cur) = app.current_track().cloned() else {
        return div().h(px(layout.player_h)).bg(p.player).into_any_element();
    };
    let is_live = app.is_playing();
    let liked = app.session.liked.contains(&cur.id);
    let has_lyrics = app.current_track_has_lyrics();
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let ledger = app.audio.build_ledger(&cur, &app.session.dsp, app.session.volume_mode, app.session.volume);
    let tier_label = tier_badge(app.session.locale, ledger.derive_tier());
    let cur_id_album = cur.id.clone();
    let cur_id_like = cur.id.clone();
    let cur_id_detail = cur.id.clone();
    let cur_artist = cur.artist.clone();

    let icon_btn = |id: &'static str,
                    ico: &'static str,
                    active: bool,
                    on_press: fn(&mut OrbisApp),
                    cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .size(px(if compact { 29.0 } else { 31.0 }))
            .rounded(px(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 15.0, if active { p.accent } else { p.subtle }))
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    let transport = div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(if compact { 8.0 } else { 10.0 }))
        .child(icon_btn("btn-shuffle", "shuffle", app.session.shuffle, OrbisApp::toggle_shuffle, cx))
        .child(icon_btn("btn-prev", "prev-fill", false, |a| a.move_track(-1, false), cx))
        .child(
            div()
                .id("btn-play-toggle")
                .size(px(if compact { 34.0 } else { 38.0 }))
                .rounded(px(999.0))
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
        .child(icon_btn("btn-next", "next-fill", false, |a| a.move_track(1, false), cx))
        .child(icon_btn(
            "btn-repeat",
            if app.session.repeat == RepeatMode::One { "repeat-1" } else { "repeat" },
            app.session.repeat != RepeatMode::Off,
            |a| {
                a.session.repeat = a.session.repeat.next();
                let lbl = repeat_toast(a.session.locale, a.session.repeat);
                a.persist();
                a.notify_toast(lbl);
            },
            cx,
        ));

    // Both clocks get a fixed width sized to the duration label, so the waveform never shifts as time ticks.
    let dur_label = format_clock(cur.duration);
    let clock_w = dur_label.len().max(4) as f32 * 7.0;
    let seek_row = div()
        .flex_1()
        .min_w(px(0.0))
        .w_full()
        .h(px(30.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(div().w(px(clock_w)).flex_shrink_0().flex().justify_end().text_size(px(10.8)).text_color(p.muted).child(format_clock(app.session.elapsed)))
        .child(render_waveform_seekbar(cur.wave, progress, p, cx))
        .child(div().w(px(clock_w)).flex_shrink_0().text_size(px(10.8)).text_color(p.muted).child(dur_label));

    let left_max: f32 = if layout.win_w >= 1120.0 { 268.0 } else if layout.win_w >= 860.0 { 216.0 } else { 184.0 };
    let text_max = (left_max - if compact { 82.0 } else { 104.0 }).max(74.0);
    let cover_sz = if compact { 42.0 } else { 50.0 };

    div()
        .h(px(layout.player_h))
        .w_full()
        .px(px(if compact { 16.0 } else { 28.0 }))
        .bg(p.player)
        .border_t_1()
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(if compact { 14.0 } else { 24.0 }))
        // Left: Cover + Track Info + Favorite tight beside info
        .child(
            div()
                .min_w(px(0.0))
                .max_w(px(left_max))
                .flex()
                .items_center()
                .gap(px(if compact { 9.0 } else { 12.0 }))
                .child(
                    div()
                        .id("now-cover-btn")
                        .size(px(cover_sz))
                        .rounded(px(8.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .cursor_pointer()
                        .flex_shrink_0()
                        .child(render_cover_fill(cur.cover_path.as_deref(), &cur.id, 24.0, 8.0))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AlbumDetail(cur_id_album.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .max_w(px(text_max))
                        .flex()
                        .flex_col()
                        .child(
                            div().id("now-title-link").cursor_pointer().hover(|s| s.text_color(p.accent))
                                .text_size(px(if compact { 13.4 } else { 14.4 })).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title)
                                .on_click(cx.listener(move |this, _, _, cx| { this.open_track_detail(&cur_id_detail, cx); cx.notify(); })),
                        )
                        .child(
                            div().id("now-artist-link").mt(px(2.0)).cursor_pointer().hover(|s| s.text_color(p.accent))
                                .text_size(px(12.0)).text_color(p.muted).truncate().child(cur.artist.clone())
                                .on_click(cx.listener(move |this, _, _, cx| { this.open_artist_detail(&cur_artist); cx.notify(); })),
                        ),
                )
                .child(
                    div()
                        .id("now-like-btn")
                        .size(px(30.0))
                        .rounded(px(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.5, if liked { p.accent } else { p.subtle }))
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
                .min_w(px(0.0))
                .max_w(px(780.0))
                .flex()
                .when(compact, |el| el.flex_col().items_center().justify_center().gap(px(5.0)))
                .when(!compact, |el| el.items_center().gap(px(20.0)))
                .child(transport)
                .child(seek_row),
        )
        // Right: Karaoke Lyrics (when track has lyrics) + Queue Shortcut + Fidelity Pill
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .when(has_lyrics, |el| {
                    let kar_on = app.karaoke_open;
                    el.child(
                        div()
                            .id("btn-player-karaoke")
                            .h(px(30.0)).px(px(if hide_badge_text { 8.0 } else { 10.0 })).rounded(px(999.0))
                            .bg(if kar_on { p.active_glass } else { p.badge_bg })
                            .border_1().border_color(if kar_on { p.accent } else { p.badge_border })
                            .flex().items_center().gap(px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                            .child(icon_svg("mic-vocal", 13.5, p.accent))
                            .when(!hide_badge_text, |el| {
                                el.child(div().text_size(px(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("KARAOKE"))
                            })
                            .on_click(cx.listener(|this, _, _, cx| { this.toggle_karaoke(cx); cx.notify(); })),
                    )
                })
                .child(
                    div()
                        .id("btn-player-queue")
                        .size(px(31.0))
                        .rounded(px(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(if app.nav == ActiveNav::Queue { p.active_glass } else { gpui::rgba(0x00000000) })
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("list-music", 15.5, if app.nav == ActiveNav::Queue { p.accent } else { p.subtle }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.nav == ActiveNav::Queue { this.go_home(); } else { this.open_queue(); }
                            cx.notify();
                        })),
                )
                .child({
                    let clipped = ledger.clipped_samples > 0;
                    let (p_bg, p_bd, p_fg) = if clipped {
                        (gpui::rgba(0xef444424), gpui::rgba(0xef4444cc), gpui::rgba(0xf87171ff))
                    } else {
                        (p.badge_bg, p.badge_border, p.accent)
                    };
                    div()
                        .id("btn-fidelity-pill")
                        .px(px(if hide_badge_text { 8.0 } else { 9.0 })).py(px(4.5)).rounded(px(999.0))
                        .bg(p_bg).border_1().border_color(p_bd)
                        .flex().items_center().gap(px(6.0)).cursor_pointer().hover(|s| s.border_color(p_fg))
                        .when(clipped, |el| el.child(div().size(px(6.0)).rounded(px(999.0)).bg(gpui::rgba(0xef4444ff))))
                        .child(icon_svg("audio-lines", 12.5, p_fg))
                        .when(!hide_badge_text, |el| {
                            el.child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(p_fg).child(if clipped { "CLIP" } else { tier_label }))
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::FidelityLedger);
                            cx.notify();
                        }))
                }),
        )
        .into_any_element()
}
