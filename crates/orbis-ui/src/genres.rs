use crate::cover::render_genre_cover;
use crate::genre_detail::render_genre_detail;
use crate::i18n::{t, tf};
use crate::library_logic::{GenreIndexGroup, GenreSort, genre_index_groups};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::view_controls::render_sort_select;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, prelude::*, rgb, rgba,
};
use std::rc::Rc;

impl OrbisApp {
    /// Genres of the library, grouped once per catalog edit and view setting. Resolve only the one opened.
    pub fn genre_groups(&self, include_all: bool) -> Rc<Vec<GenreIndexGroup>> {
        let fp = crate::tracks::TracksViewState::tracks_fingerprint(&self.tracks, self.tracks_rev);
        self.genre_groups_cache.get((fp, self.genre_sort, include_all), || genre_index_groups(&self.tracks, self.genre_sort, include_all))
    }
}

pub fn render_genres_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(selected) = app.selected_genre.as_deref() {
        let all_groups = app.genre_groups(true);
        if let Some(group) = all_groups.iter().find(|g| g.name.eq_ignore_ascii_case(selected)) {
            return render_genre_detail(app, group, p, cx);
        }
    }
    let groups = app.genre_groups(!app.genre_only_library);
    render_genres_mosaic(app, &groups, p, cx)
}

fn scope_pill(id: &'static str, label: &'static str, active: bool, only_lib: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .id(id)
        .h(p.px(26.0))
        .px(p.px(11.0))
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(p.text(12.2))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if active { p.ink } else { p.muted })
        .bg(if active { p.active_glass } else { rgba(0x00000000) })
        .border(p.bw())
        .border_color(if active { p.badge_border } else { rgba(0x00000000) })
        .hover(|s| s.text_color(p.ink))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.genre_only_library = only_lib;
            cx.notify();
        }))
        .into_any_element()
}

fn render_genres_mosaic(app: &OrbisApp, groups: &[GenreIndexGroup], p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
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
        let wide_slot = if cols == 3 && chunk.len() == 3 { Some(row_idx % 3) } else { None };
        let mut cards: Vec<AnyElement> = Vec::with_capacity(cols);
        for (col_idx, g) in chunk.iter().enumerate() {
            let is_wide = wide_slot == Some(col_idx);
            let name = g.name.clone();
            let seed = format!("genre-{}", g.name.to_lowercase());
            let has_tracks = !g.tracks.is_empty();
            let tr_n = g.tracks.len().to_string();
            let badge = tf(loc, "modal.tracks_count", &[("n", &tr_n)]);
            let lead_cover = g.lead.and_then(|i| app.tracks[i].cover_path.as_deref());
            let mut card =
                div()
                    .id(SharedString::from(format!("genre-card-{row_idx}-{col_idx}")))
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
                        div().absolute().left_0().right_0().bottom(p.px(20.0)).px(p.px(18.0)).flex().justify_center().child(
                            div().text_size(p.text(title_sz)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf8f6fc)).truncate().child(name.clone()),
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
        rows.push(div().w_full().flex().gap(p.px(14.0)).children(cards).into_any_element());
    }

    let scope_bar = div()
        .h(p.px(36.0))
        .p(p.px(3.0))
        .rounded(p.r(999.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(2.0))
        .child(scope_pill("genres-scope-all", t(loc, "genres.scope_all"), !app.genre_only_library, false, p, cx))
        .child(scope_pill("genres-scope-lib", t(loc, "genres.scope_library"), app.genre_only_library, true, p, cx));

    div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(20.0))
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
                                .line_height(p.px(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "genres.title")),
                        )
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                        .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(tf(
                            loc,
                            "genres.count",
                            &[("n", &count_str)],
                        ))),
                )
                .child(div().flex().flex_wrap().items_center().justify_end().gap(p.px(8.0)).child(scope_bar).child(render_sort_select(
                    "genres-sort",
                    app.genre_sort,
                    GenreSort::toggle,
                    GenreSort::label_key,
                    |a, v| a.genre_sort = v,
                    36.0,
                    app,
                    p,
                    cx,
                ))),
        )
        .child(div().w_full().flex().flex_col().gap(p.px(14.0)).children(rows))
        .into_any_element()
}
