use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use std::collections::HashSet;

pub fn render_listen_later_hero(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 112.0 } else { 138.0 };
    let all_ids = app.all_listen_later_track_ids();
    let has_playable = !all_ids.is_empty();

    let mut seen_covers = HashSet::new();
    let mut covers = Vec::new();
    for id in &all_ids {
        if let Some(tr) = app.track_by_id(id) {
            let key = tr
                .cover_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| tr.id.clone());
            if seen_covers.insert(key) {
                covers.push(tr);
                if covers.len() == 4 {
                    break;
                }
            }
        }
    }

    let artwork = super::artwork::render_hero_artwork(&covers, cover_sz, p);

    div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(16.0))
        .w_full()
        .p(p.px(if stacked { 16.0 } else { 22.0 }))
        .rounded(p.r(14.0))
        .border(p.bw())
        .border_color(p.edge)
        .bg(linear_gradient(
            125.0,
            linear_color_stop(p.active_glass, 0.0),
            linear_color_stop(p.card, 1.0),
        ))
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(14.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(artwork)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(
                    div()
                        .text_size(p.text(10.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(t(loc, "later.badge")),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(p.text(if stacked { 26.0 } else { 34.0 }))
                                .line_height(p.text(if stacked { 30.0 } else { 38.0 }))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "later.title")),
                        )
                        .child(
                            div()
                                .text_size(p.text(if stacked { 26.0 } else { 34.0 }))
                                .line_height(p.text(if stacked { 30.0 } else { 38.0 }))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("."),
                        ),
                )
                .child(
                    div()
                        .text_size(p.text(13.0))
                        .text_color(p.subtle)
                        .child(t(loc, "later.empty_title")),
                )
                .when(has_playable, |el| {
                    el.child(
                        div()
                            .mt(p.px(4.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(p.px(10.0))
                            .child(
                                div()
                                    .id("later-play-all")
                                    .h(p.px(36.0))
                                    .px(p.px(16.0))
                                    .rounded(p.r(999.0))
                                    .bg(p.primary_btn)
                                    .text_color(p.primary_ink)
                                    .flex()
                                    .items_center()
                                    .gap(p.px(7.0))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.92))
                                    .child(icon_svg("play-fill", 13.0 * z, p.primary_ink))
                                    .child(
                                        div()
                                            .text_size(p.text(12.8))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(t(loc, "hero.play")),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.play_all_listen_later(false);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("later-shuffle-all")
                                    .h(p.px(36.0))
                                    .px(p.px(14.0))
                                    .rounded(p.r(999.0))
                                    .border(p.bw())
                                    .border_color(p.edge)
                                    .flex()
                                    .items_center()
                                    .gap(p.px(7.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                    .child(icon_svg("shuffle", 13.0 * z, p.ink))
                                    .child(
                                        div()
                                            .text_size(p.text(12.6))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.ink)
                                            .child(t(loc, "genres.shuffle")),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.play_all_listen_later(true);
                                        cx.notify();
                                    })),
                            ),
                    )
                }),
        )
        .into_any_element()
}
