use super::super::state::format_total_duration;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div,
};

pub fn render_favorites_header(
    app: &OrbisApp,
    visible_ids: Vec<String>,
    total_tracks: usize,
    total_mixes: usize,
    total_secs: f64,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let ids_shuf = visible_ids.clone();
    let can_play = !visible_ids.is_empty();
    let tr_n = total_tracks.to_string();
    let mix_n = total_mixes.to_string();
    let dur = format_total_duration(total_secs);
    let summary = if total_tracks == 0 && total_mixes == 0 {
        t(loc, "favs.empty_summary").to_string()
    } else if total_mixes > 0 {
        format!(
            "{} · {} · {dur}",
            tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
            tf(loc, "favs.mixes_count", &[("n", &mix_n)])
        )
    } else {
        format!("{} · {dur}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]))
    };

    let z = p.m.zoom;
    let split_play = div()
        .h(p.px(38.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .overflow_hidden()
        .flex()
        .items_center()
        .opacity(if can_play { 1.0 } else { 0.45 })
        .child(
            div()
                .id("favs-play-all")
                .h_full()
                .pl(p.px(18.0))
                .pr(p.px(14.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.88))
                .child(icon_svg("play-fill", 13.5 * z, p.primary_ink))
                .child(
                    div()
                        .text_size(p.text(13.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.primary_ink)
                        .child(t(loc, "hero.play")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !visible_ids.is_empty() {
                        this.start_queue(
                            visible_ids.clone(),
                            0,
                            t(this.session.locale, "nav.favorites"),
                            None,
                        );
                        cx.notify();
                    }
                })),
        )
        .child(div().w(p.px(1.0)).h(p.px(18.0)).bg(Rgba {
            a: 0.25,
            ..p.primary_ink
        }))
        .child(
            div()
                .id("favs-shuffle-all")
                .h_full()
                .pl(p.px(11.0))
                .pr(p.px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(icon_svg("shuffle", 13.5 * z, p.primary_ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !ids_shuf.is_empty() {
                        this.start_shuffled_queue(
                            ids_shuf.clone(),
                            t(this.session.locale, "nav.favorites"),
                            None,
                        );
                        cx.notify();
                    }
                })),
        );

    div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(16.0))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_end()
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .line_height(p.text(36.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(loc, "nav.favorites")),
                )
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .line_height(p.text(36.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent)
                        .child("."),
                )
                .child(
                    div()
                        .ml(p.px(12.0))
                        .pb(p.px(4.5))
                        .text_size(p.text(13.5))
                        .line_height(p.text(16.0))
                        .text_color(p.muted)
                        .child(summary),
                ),
        )
        .child(split_play)
        .into_any_element()
}
