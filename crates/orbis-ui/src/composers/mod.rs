mod cards;
mod detail;
pub mod logic;
#[cfg(test)]
pub(crate) mod old_grouping;
#[cfg(test)]
pub(crate) mod oracle_fixture;
#[cfg(test)]
pub(crate) mod oracle_tests;
mod play;

pub use logic::ComposersViewState;

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::page_rows::{row_range, windowed_rows};
use crate::view_controls::{render_empty_hero_panel, render_focus_chips, render_focus_fav_controls, render_hero_btn, render_play_shuffle_pill};
use cards::{render_composer_card, render_composer_medallions};
use detail::render_composer_detail;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};
use logic::resolve_track_composers;
use orbis_types::library_query::Listing;

pub fn render_composers_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.composers_view;
    if let Some(name) = st.selected.as_deref() {
        let (key, query) = (name.to_lowercase(), st.query());
        let want = key.clone();
        after_render(cx, move |pages, cx| pages.composer_group.want(query, want, cx));
        match app.pages.composer_group.get(&key) {
            Some(group) if !group.tracks.is_empty() => return render_composer_detail(app, name, group, p, cx),
            // The composer is read; until it lands the page draws nothing.
            None => return div().into_any_element(),
            // Its tracks are gone: the grid.
            Some(_) => {}
        }
    }
    render_composers_grid(app, p, cx)
}

fn render_composers_grid(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let src = &app.pages.composers;
    let count = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let loc = app.session.locale;
    let st = &app.composers_view;
    let can_play = count > 0;
    let count_n = count.to_string();
    let title_key = if st.classical_only { "composers.title_classical" } else { "composers.title_all" };
    let toggle_key = if st.classical_only { "composers.show_all" } else { "composers.show_classical" };
    let cols = app.layout.artist_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 16.0 } else { 24.0 };
    let avatar_sz = app.layout.artist_avatar_sz(cols, gap);
    let cur = app.current_track().map(|t| resolve_track_composers(t, &app.classical_graph)).unwrap_or_default();
    let is_live = app.is_playing();
    // Avatar + 12px + 2px margins + 26px row padding, plus the name and count lines (font-scaled, line-height 1.618).
    let row_h = p.px(avatar_sz + 40.0) + p.text((13.8 + 11.8) * 1.618);

    // The cards on screen (and the covers they need) are read after this frame; a page landing repaints.
    let row_count = count.div_ceil(cols);
    let (top, vh) = st.row_windows[0].get();
    let visible = row_range(top, vh, f32::from(row_h), row_count);
    let wanted = (visible.start * cols) as u64..((visible.end * cols).min(count)) as u64;
    let leads: Vec<String> = (wanted.start..wanted.end).filter_map(|n| src.row(n)).map(|g| g.lead_id.clone()).collect();
    let listing = Listing::Composers(st.query());
    after_render(cx, move |pages, cx| {
        pages.composers.set_listing(listing);
        pages.composers.want(wanted, cx);
        for id in &leads {
            pages.cache.get(id, cx);
        }
    });

    let rows = windowed_rows(&st.row_windows[0], row_count, row_h, |r_idx| {
        let mut cards: Vec<AnyElement> = Vec::with_capacity(cols);
        for n in r_idx * cols..((r_idx + 1) * cols).min(count) {
            // A card not read yet leaves its cell blank in a row of the same height.
            cards.push(match src.row(n as u64) {
                Some(g) => render_composer_card(app, g, avatar_sz, (cur.as_slice(), is_live), p, cx),
                None => div().flex_1().min_w(p.px(0.0)).into_any_element(),
            });
        }
        for _ in cards.len()..cols {
            cards.push(div().flex_1().min_w(p.px(0.0)).into_any_element());
        }
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(cards).into_any_element()
    });

    let body = if src.total().is_none() {
        div().into_any_element()
    } else if src.is_empty() {
        let mut actions =
            vec![render_hero_btn("comp-add-music", "plus", t(loc, "composers.add_music"), true, p, |this, cx| this.import_library_folders(cx), cx)];
        if st.classical_only {
            actions.push(render_hero_btn(
                "comp-hero-all",
                "composer",
                t(loc, "composers.show_all"),
                false,
                p,
                |this, _| this.composers_view.classical_only = false,
                cx,
            ));
        }
        render_empty_hero_panel(
            render_composer_medallions(p),
            t(loc, "composers.hero_badge"),
            t(loc, "composers.hero_title"),
            t(loc, "composers.hero_sub"),
            actions,
            p,
        )
    } else {
        rows.into_any_element()
    };

    div()
        .id("composers-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(18.0))
                .flex()
                .flex_col()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(p.px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_size(p.text(32.0))
                                        .line_height(p.px(36.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .child(t(loc, title_key)),
                                )
                                .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                                .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(tf(
                                    loc,
                                    "composers.count",
                                    &[("n", &count_n)],
                                )))
                                .child(
                                    div()
                                        .id("comp-scope-link")
                                        .ml(p.px(14.0))
                                        .pb(p.px(4.5))
                                        .cursor_pointer()
                                        .text_size(p.text(13.5))
                                        .line_height(p.px(16.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.accent)
                                        .hover(|s| s.opacity(0.82))
                                        .child(t(loc, toggle_key))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.composers_view.classical_only = !this.composers_view.classical_only;
                                            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .justify_end()
                                .gap(p.px(8.0))
                                .child(render_filter_control(
                                    app,
                                    FilterControlSpec {
                                        id_prefix: "comp",
                                        placeholder_key: "tracks.filter_placeholder",
                                        active: st.filter_active,
                                        query: &st.filter,
                                        on_activate: |a| a.composers_view.filter_active = true,
                                        on_clear: |a| a.composers_view.clear_filter(),
                                    },
                                    p,
                                    cx,
                                ))
                                .child(crate::view_controls::render_sort_select(
                                    "comp-sort",
                                    st.sort,
                                    crate::composers::logic::ClassicalSort::toggle,
                                    crate::composers::logic::sort_label_key,
                                    |a, v| a.composers_view.sort = v,
                                    36.0,
                                    app,
                                    p,
                                    cx,
                                ))
                                .child(render_focus_fav_controls(
                                    "comp",
                                    st.focus_open,
                                    st.fav_only,
                                    p,
                                    loc,
                                    |a| a.composers_view.focus_open = !a.composers_view.focus_open,
                                    |a| a.composers_view.fav_only = !a.composers_view.fav_only,
                                    cx,
                                ))
                                .child(render_play_shuffle_pill(
                                    "comp-all",
                                    None,
                                    t(loc, "hero.play"),
                                    t(loc, "genres.shuffle"),
                                    can_play,
                                    p,
                                    |this| this.play_composers(false),
                                    |this| this.play_composers(true),
                                    cx,
                                )),
                        ),
                )
                .when(st.focus_open, |el| {
                    el.child(render_focus_chips(
                        "comp",
                        st.focus_lossless,
                        st.focus_hires,
                        p,
                        loc,
                        |a| a.composers_view.focus_lossless = !a.composers_view.focus_lossless,
                        |a| a.composers_view.focus_hires = !a.composers_view.focus_hires,
                        cx,
                    ))
                }),
        )
        .child(body)
        .into_any_element()
}
