use crate::cover::{corner_mask, render_genre_cover};
use crate::i18n::tf;
use crate::library_logic::{GenreGroup, GenreSort};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, rgb,
    rgba,
};

pub(super) fn render_genres_mosaic(
    app: &OrbisApp,
    groups: &[GenreGroup<'_>],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (loc, z, r12) = (app.session.locale, p.m.zoom, f32::from(p.r(12.0)));
    let sort_key = match app.genre_sort {
        GenreSort::ByAlbums => "genres.sort_albums",
        GenreSort::Alphabetical => "genres.sort_alpha",
    };
    let count_str = groups.len().to_string();
    let cols = app.layout.genre_cols();
    let card_h = if cols >= 3 {
        232.0
    } else if cols == 2 {
        196.0
    } else {
        172.0
    };
    let title_sz = if cols >= 3 { 24.0 } else { 20.0 };
    let mut rows: Vec<AnyElement> = Vec::new();
    for (row_idx, chunk) in groups.chunks(cols).enumerate() {
        let wide_slot = (cols == 3 && chunk.len() == 3).then_some(row_idx % 3);
        let mut cards: Vec<AnyElement> = Vec::with_capacity(cols);
        for (col_idx, g) in chunk.iter().enumerate() {
            let is_wide = wide_slot == Some(col_idx);
            let name = g.name.clone();
            let seed = format!("genre-{}", g.name.to_lowercase());
            let has_tracks = !g.tracks.is_empty();
            let tr_n = g.tracks.len().to_string();
            let badge = tf(loc, "modal.tracks_count", &[("n", &tr_n)]);
            let lead_cover = g.lead.and_then(|t| t.cover_path.as_deref());
            let mut card = div()
                .id(SharedString::from(format!(
                    "genre-card-{row_idx}-{col_idx}"
                )))
                .relative()
                .flex_1()
                .min_w(p.px(0.0))
                .h(p.px(card_h))
                .rounded(p.r(12.0))
                .overflow_hidden()
                .bg(p.card)
                .cursor_pointer()
                .child(render_genre_cover(
                    &g.name,
                    lead_cover,
                    &seed,
                    (if is_wide { 74.0 } else { 62.0 }) * z,
                    r12,
                ))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(p.r(12.0))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(rgba(0x09080f12), 0.0),
                            linear_color_stop(rgba(0x09080fe2), 1.0),
                        )),
                )
                .child(corner_mask(r12, p.canvas))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(p.r(12.0))
                        .border(p.bw())
                        .border_color(rgba(0xffffff1c))
                        .hover(|s| s.border_color(p.accent)),
                )
                .when(has_tracks, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(p.px(12.0))
                            .right(p.px(12.0))
                            .px(p.px(9.0))
                            .py(p.px(3.5))
                            .rounded(p.r(999.0))
                            .bg(rgba(0x0e0d14aa))
                            .border(p.bw())
                            .border_color(rgba(0xffffff24))
                            .text_size(p.text(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgba(0xf4f2f8e6))
                            .child(badge),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(p.px(20.0))
                        .px(p.px(18.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .text_size(p.text(title_sz))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xf8f6fc))
                                .truncate()
                                .child(name.clone()),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected_genre = Some(name.clone());
                    this.genre_bio_expanded = false;
                    cx.notify();
                }));
            if is_wide {
                card.style().flex_grow = Some(2.0);
            }
            cards.push(card.into_any_element());
        }
        for _ in chunk.len()..cols {
            cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
        }
        rows.push(
            div()
                .w_full()
                .flex()
                .gap(p.px(14.0))
                .children(cards)
                .into_any_element(),
        );
    }

    let header = super::render_genres_header(app, sort_key, &count_str, p, cx);
    div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(14.0))
                .children(rows),
        )
        .into_any_element()
}
