mod card;

use crate::genre_catalog::lookup_genre_meta;
use crate::genre_detail::render_genre_detail;
use crate::i18n::{t, tf};
use crate::library_logic::GenreSort;
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::page_rows::{row_range, windowed_rows};
use crate::view_controls::render_sort_select;
use card::{card_size, genre_card, placeholder_card};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, rgba};
use orbis_types::library_query::{GenreCards, Listing};

/// Space between card rows.
const ROW_GAP: f32 = 14.0;

pub fn render_genres_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    // A genre the library no longer has (and the encyclopedia does not know) falls back to the grid.
    if let Some(selected) = app.selected_genre.as_deref()
        && !app.pages.genre_facts(selected).is_some_and(|f| f.tracks == 0 && lookup_genre_meta(selected).is_none())
    {
        return render_genre_detail(app, selected, p, cx);
    }
    render_genres_mosaic(app, p, cx)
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
            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Genres)), cx);
        }))
        .into_any_element()
}

fn render_genres_mosaic(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let src = &app.pages.genres;
    let total = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let count_str = total.to_string();

    let cols = app.layout.genre_cols();
    let size = card_size(cols);
    let row_h = p.px(size.0) + p.px(ROW_GAP);
    let n_rows = total.div_ceil(cols);
    let (top, vh) = app.genre_table.row_window.get();
    let rows = row_range(top, vh, f32::from(row_h), n_rows);
    let shown = (rows.start * cols) as u64..(rows.end * cols).min(total) as u64;
    let listing = Listing::Genres(GenreCards { by_albums: app.genre_sort == GenreSort::ByAlbums, include_all: !app.genre_only_library });
    // Covers come from the cards' lead tracks, read in one batch for the cards on screen.
    let leads: Vec<String> = shown.clone().filter_map(|n| src.row(n)).filter(|g| !g.lead_id.is_empty()).map(|g| g.lead_id.clone()).collect();
    after_render(cx, move |pages, cx| {
        pages.genres.set_listing(listing);
        pages.genres.want(shown, cx);
        for id in &leads {
            pages.cache.get(id, cx);
        }
    });

    let grid = windowed_rows(&app.genre_table.row_window, n_rows, row_h, |row_idx| {
        let first = row_idx * cols;
        let in_row = cols.min(total.saturating_sub(first));
        let wide_slot = if cols == 3 && in_row == 3 { Some(row_idx % 3) } else { None };
        let mut cards: Vec<AnyElement> = Vec::with_capacity(cols);
        for col_idx in 0..in_row {
            cards.push(match src.row((first + col_idx) as u64) {
                Some(g) => genre_card(app, g, wide_slot == Some(col_idx), size, p, cx),
                None => placeholder_card(size.0, p),
            });
        }
        for _ in in_row..cols {
            cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
        }
        div().w_full().h(row_h).pb(p.px(ROW_GAP)).flex().gap(p.px(ROW_GAP)).children(cards).into_any_element()
    });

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
        .pb(p.px(22.0))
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
        .child(grid)
        .into_any_element()
}
