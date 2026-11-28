mod artwork;
mod plain;
mod synced;

use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use artwork::render_artwork_column;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use plain::{render_no_lyrics, render_plain_lyrics};
use synced::render_synced_karaoke;

/// Full-stage live Karaoke overlay above the Player Bar using pre-parsed lyrics (zero per-frame LRC parsing).
pub fn render_karaoke_overlay(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let Some(cur) = app.current_track().cloned() else {
        return div().into_any_element();
    };
    let (wide, z) = (app.layout.win_w >= 860.0, p.m.zoom);
    let meta = app.engine_ui.meta.track_meta.get(&cur.id);
    let busy = app.engine_ui.meta.busy_tracks.contains(&cur.id);
    let elapsed = app.audio.elapsed();
    let mono = app.engine_ui.theme_metrics.mono_font.clone();

    let (source_badge, stage_body) = match app.track_parsed_lyrics(&cur.id) {
        Some((src, parsed)) => {
            let badge = if parsed.synced {
                format!("{src} · Synced")
            } else {
                format!("{src} · Plain")
            };
            let body = if parsed.synced {
                render_synced_karaoke(parsed, elapsed, cur.duration, mono, p, cx)
            } else {
                render_plain_lyrics(parsed, &cur.id, busy, p, cx)
            };
            (badge, body)
        }
        None => ("No Lyrics".into(), render_no_lyrics(&cur.id, busy, p, cx)),
    };

    let tid_info = cur.id.clone();
    let top_bar = div()
        .w_full()
        .h(p.px(52.0))
        .px(p.px(24.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .px(p.px(9.0))
                        .py(p.px(3.5))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .child(icon_svg("mic-vocal", 12.0 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(10.6))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child("KARAOKE"),
                        ),
                )
                .child(
                    div()
                        .text_size(p.text(11.8))
                        .text_color(p.muted)
                        .child(source_badge),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(
                    div()
                        .id("kar-meta-btn")
                        .h(p.px(30.0))
                        .px(p.px(12.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 12.0 * z, p.accent))
                        .child(
                            div()
                                .text_size(p.text(11.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child("Track Metadata"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_track_metadata(&tid_info, cx);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("kar-close-btn")
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("x", 15.0 * z, p.ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.karaoke_open = false;
                            cx.notify();
                        })),
                ),
        );

    div()
        .id("karaoke-overlay")
        .absolute()
        .top(p.px(36.0))
        .left_0()
        .right_0()
        .bottom(p.px(app.layout.player_h))
        .bg(p.canvas)
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(top_bar)
        .child(
            div()
                .flex_1()
                .min_h(p.px(0.0))
                .w_full()
                .px(p.px(if wide { 44.0 } else { 20.0 }))
                .py(p.px(24.0))
                .flex()
                .when(wide, |el| el.flex_row().items_center().gap(p.px(44.0)))
                .when(!wide, |el| el.flex_col().items_center().gap(p.px(18.0)))
                .child(render_artwork_column(&cur, meta, wide, p))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .min_h(p.px(0.0))
                        .w_full()
                        .h_full()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(stage_body),
                ),
        )
        .into_any_element()
}
