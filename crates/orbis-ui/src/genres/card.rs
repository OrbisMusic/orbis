use crate::cover::render_genre_cover;
use crate::i18n::tf;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, prelude::*, rgb, rgba,
};
use orbis_types::library_query::GroupRow;

/// Size of the grid's cards: `(card height, title size)` by column count.
pub(super) fn card_size(cols: usize) -> (f32, f32) {
    let card_h = if cols >= 3 {
        232.0
    } else if cols == 2 {
        196.0
    } else {
        172.0
    };
    (card_h, if cols >= 3 { 24.0 } else { 20.0 })
}

/// A card whose row has not been read yet: same size, no content.
pub(super) fn placeholder_card(card_h: f32, p: Palette) -> AnyElement {
    div().flex_1().min_w(p.px(0.0)).h(p.px(card_h)).rounded(p.r(12.0)).bg(p.card).into_any_element()
}

pub(super) fn genre_card(
    app: &OrbisApp,
    g: &GroupRow,
    is_wide: bool,
    (card_h, title_sz): (f32, f32),
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let name = g.name.clone();
    let seed = format!("genre-{}", g.name.to_lowercase());
    let has_tracks = g.track_count > 0;
    let badge = tf(loc, "modal.tracks_count", &[("n", &g.track_count.to_string())]);
    let lead_cover = (!g.lead_id.is_empty()).then(|| app.pages.cache.cached(&g.lead_id)).flatten().and_then(|t| t.cover_path.as_deref());
    let mut card = div()
        .id(SharedString::from(format!("genre-card-{}", g.name)))
        .relative()
        .flex_1()
        .min_w(p.px(0.0))
        .h(p.px(card_h))
        .rounded(p.r(12.0))
        .overflow_hidden()
        .bg(p.card)
        .cursor_pointer()
        .child(render_genre_cover(&g.name, lead_cover, &seed, p.r(12.0)))
        .child(div().absolute().inset_0().rounded(p.r(12.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x09080f12), 0.0),
            linear_color_stop(rgba(0x09080fe2), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(12.0)).border(p.bw()).border_color(rgba(0xffffff1c)).hover(|s| s.border_color(p.accent)))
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
                .child(div().text_size(p.text(title_sz)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf8f6fc)).truncate().child(name.clone())),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.selected_genre = Some(name.clone());
            this.genre_bio_expanded = false;
            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Genres)), cx);
        }));
    if is_wide {
        card.style().flex_grow = Some(2.0);
    }
    card.into_any_element()
}
