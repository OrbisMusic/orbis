use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_genre_cover};
use crate::i18n::{t, tf};
use crate::library_logic::GenreGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, rgb,
    rgba,
};

use gpui::Div;

pub(super) fn render_hero(
    app: &OrbisApp,
    group: &GenreGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let has_tracks = !group.tracks.is_empty();
    let ids: Vec<String> = group.tracks.iter().map(|t| t.id.clone()).collect();
    let ids_shuf = ids.clone();
    let (genre_play, genre_shuf) = (group.name.clone(), group.name.clone());
    let seed = format!("genre-{}", group.name.to_lowercase());
    let lead_cover = group.lead.and_then(|t| t.cover_path.as_deref());
    let (alb_n, tr_n) = (
        group.album_count.to_string(),
        group.tracks.len().to_string(),
    );
    let meta_counts = format!(
        "{} · {}",
        tf(loc, "shelf.albums_count", &[("n", &alb_n)]),
        tf(loc, "modal.tracks_count", &[("n", &tr_n)])
    );

    let hero_actions = if has_tracks {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(p.px(10.0))
            .child(
                div()
                    .id("genre-play-all")
                    .h(p.px(38.0))
                    .px(p.px(18.0))
                    .rounded(p.r(999.0))
                    .bg(p.primary_btn)
                    .text_color(p.primary_ink)
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.92))
                    .child(icon_svg("play-fill", 14.0 * z, p.primary_ink))
                    .child(
                        div()
                            .text_size(p.text(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(loc, "hero.play")),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.start_queue(ids.clone(), 0, genre_play.clone(), None);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("genre-shuffle-all")
                    .h(p.px(38.0))
                    .px(p.px(15.0))
                    .rounded(p.r(999.0))
                    .bg(rgba(0x16141eb8))
                    .border(p.bw())
                    .border_color(rgba(0xffffff38))
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("shuffle", 14.0 * z, rgb(0xf5f2fa)))
                    .child(
                        div()
                            .text_size(p.text(12.6))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xf5f2fa))
                            .child(t(loc, "genres.shuffle")),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.start_shuffled_queue(ids_shuf.clone(), genre_shuf.clone(), None);
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .ml(p.px(6.0))
                    .text_size(p.text(12.4))
                    .text_color(rgba(0xf4f2f8cc))
                    .child(meta_counts),
            )
            .into_any_element()
    } else {
        div()
            .text_size(p.text(13.0))
            .text_color(rgba(0xf4f2f8b8))
            .child(t(loc, "genres.empty_meta"))
            .into_any_element()
    };

    let compact_hero = app.layout.content_w < 680.0;
    let r14 = f32::from(p.r(14.0));
    div()
        .relative()
        .mt(p.px(46.0))
        .when(!compact_hero, |el| el.mx(p.px(-16.0)))
        .h(p.px(if compact_hero { 268.0 } else { 340.0 }))
        .rounded(p.r(14.0))
        .overflow_hidden()
        .bg(p.card)
        .child(render_genre_cover(
            &group.name,
            lead_cover,
            &seed,
            96.0 * z,
            r14,
        ))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(p.r(14.0))
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(rgba(0x09080f2e), 0.0),
                    linear_color_stop(rgba(0x09080fea), 1.0),
                )),
        )
        .child(corner_mask(r14, p.canvas))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(p.r(14.0))
                .border(p.bw())
                .border_color(rgba(0xffffff1c)),
        )
        .child(
            div()
                .id("genre-back-btn")
                .absolute()
                .top(p.px(16.0))
                .right(p.px(18.0))
                .h(p.px(30.0))
                .pl(p.px(9.0))
                .pr(p.px(12.0))
                .rounded(p.r(999.0))
                .bg(rgba(0x0e0d14b8))
                .border(p.bw())
                .border_color(rgba(0xffffff34))
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0x181622dc)).border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0 * z, rgb(0xf5f2fa)))
                .child(
                    div()
                        .text_size(p.text(12.2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0xf5f2fa))
                        .child(t(loc, "genres.title")),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.selected_genre = None;
                    this.genre_bio_expanded = false;
                    cx.notify();
                })),
        )
        .child(
            div()
                .absolute()
                .left(p.px(if compact_hero { 20.0 } else { 28.0 }))
                .right(p.px(if compact_hero { 20.0 } else { 28.0 }))
                .bottom(p.px(22.0))
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(
                    div()
                        .text_size(p.text(if compact_hero { 30.0 } else { 42.0 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xf8f6fc))
                        .truncate()
                        .child(group.name.clone()),
                )
                .child(hero_actions),
        )
}
