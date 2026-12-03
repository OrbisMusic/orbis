mod empty;
pub mod logic;
#[cfg(test)]
mod old_grouping;
mod open_work;
#[cfg(test)]
mod oracle_tests;
mod play;
mod recording_row;
mod work_row;

pub use logic::CompositionsViewState;

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::i18n::t;
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::page_rows::{row_range, windowed_rows};
use crate::view_controls::{FocusHandlers, FocusSpec, render_focus_fav_controls, render_focus_panel, render_play_shuffle_pill};
use empty::render_empty_works;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use open_work::open_work;
use orbis_types::classical_view::normalize_composition_title;
use orbis_types::library_query::Listing;
use work_row::{render_work_row, work_row_h};

/// The key of the work the playing track belongs to: its work, else its normalised title.
fn current_work_key(app: &OrbisApp) -> Option<String> {
    let tr = app.current_track()?;
    match app.classical_graph.work_by_track.get(&tr.id) {
        Some((wid, ..)) => Some(format!("work:{wid}")),
        None => Some(normalize_composition_title(&tr.title).to_lowercase()).filter(|k| !k.is_empty()),
    }
}

pub fn render_compositions_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let src = &app.pages.compositions;
    let n = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    let can_play = n > 0;
    let title_key = if st.classical_only { "compositions.title_classical" } else { "compositions.title_all" };
    let toggle_key = if st.classical_only { "compositions.show_all" } else { "compositions.show_classical" };
    let row_h = work_row_h(p) + p.bw();
    // The open work sits among the rows at its place in the list, known once its tracks are read.
    let [before, after] = &st.row_windows;
    let at = |range: &std::ops::Range<usize>, offset: usize| (range.start + offset) as u64..(range.end + offset) as u64;
    let place = st.selected.as_deref().and_then(|k| app.pages.work_group.get(k)?.rank);
    let sel = place.and_then(|r| usize::try_from(r).ok()).filter(|&r| r < n).unwrap_or(n);
    let (top, vh) = before.get();
    let first = row_range(top, vh, f32::from(row_h), sel);
    let (top, vh) = after.get();
    let last = row_range(top, vh, f32::from(row_h), n.saturating_sub(sel + 1));
    let wanted = if sel < n {
        match (first.is_empty(), last.is_empty()) {
            (false, false) => first.start as u64..(sel + 1 + last.end) as u64,
            (true, false) => (if last.start == 0 { sel } else { sel + 1 + last.start }) as u64..(sel + 1 + last.end) as u64,
            (false, true) => first.start as u64..(if first.end == sel { sel + 1 } else { first.end }) as u64,
            (true, true) => sel as u64..(sel + 1) as u64,
        }
    } else {
        at(&first, 0)
    };
    let leads: Vec<String> = (wanted.start..wanted.end).filter_map(|i| src.row(i)).map(|r| r.lead_id.clone()).collect();
    let (listing, query, open_key) = (Listing::Compositions(app.compositions_query()), app.compositions_query(), st.selected.clone());
    after_render(cx, move |pages, cx| {
        pages.compositions.set_listing(listing);
        pages.compositions.want(wanted, cx);
        for id in &leads {
            pages.cache.get(id, cx);
        }
        if let Some(key) = open_key {
            pages.work_group.want(query, key, cx);
        }
    });
    let current = current_work_key(app);

    let body = if src.total().is_none() {
        div().into_any_element()
    } else if src.is_empty() {
        render_empty_works(loc, p, cx)
    } else {
        let row = |i: usize, cx: &mut Context<'_, OrbisApp>| match src.row(i as u64) {
            // A row not read yet keeps its height.
            None => div().w_full().h(row_h).into_any_element(),
            Some(g) => {
                let open = (st.selected.as_deref() == Some(g.key.as_str())).then(|| open_work(app, &g.key)).flatten();
                render_work_row(app, g, open.as_ref(), current.as_deref(), p, cx)
            }
        };
        // Only rows near the viewport are built; the open work is taller, so the lists before and after it window separately.
        let mut list = div().w_full().border_t(p.bw()).border_color(p.edge).flex().flex_col().child(windowed_rows(before, sel, row_h, |i| row(i, cx)));
        if sel < n {
            list = list.child(row(sel, cx)).child(windowed_rows(after, n - sel - 1, row_h, |i| row(sel + 1 + i, cx)));
        }
        list.into_any_element()
    };

    div()
        .id("compositions-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).mb(p.px(18.0)).flex().flex_col().gap(p.px(12.0)).child(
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
                            .child(
                                div()
                                    .id("compo-scope-link")
                                    .ml(p.px(12.0))
                                    .pb(p.px(4.5))
                                    .cursor_pointer()
                                    .text_size(p.text(13.5))
                                    .line_height(p.px(16.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.accent)
                                    .hover(|s| s.opacity(0.82))
                                    .child(t(loc, toggle_key))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.compositions_view.classical_only = !this.compositions_view.classical_only;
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
                                    id_prefix: "compo",
                                    placeholder_key: "tracks.filter_placeholder",
                                    active: st.filter_active,
                                    query: &st.filter,
                                    on_activate: |a| a.compositions_view.filter_active = true,
                                    on_clear: |a| a.compositions_view.clear_filter(),
                                },
                                p,
                                cx,
                            ))
                            .child(crate::view_controls::render_sort_select(
                                "compo-sort",
                                st.sort,
                                crate::composers::logic::ClassicalSort::toggle,
                                crate::compositions::logic::sort_label_key,
                                |a, v| a.compositions_view.sort = v,
                                36.0,
                                app,
                                p,
                                cx,
                            ))
                            .child(render_focus_fav_controls(
                                "compo",
                                st.focus_open || st.focus_lossless || st.focus_hires,
                                st.fav_only,
                                p,
                                loc,
                                |a, cx| a.toggle_focus("compo", a.compositions_view.focus_open, |app, v| app.compositions_view.focus_open = v, cx),
                                |a| a.compositions_view.fav_only = !a.compositions_view.fav_only,
                                cx,
                            ))
                            .child(render_play_shuffle_pill(
                                "compo-all",
                                None,
                                t(loc, "hero.play"),
                                t(loc, "genres.shuffle"),
                                can_play,
                                p,
                                |this| this.play_works(false),
                                |this| this.play_works(true),
                                cx,
                            )),
                    ),
            ),
        )
        .children(render_focus_panel(
            app,
            FocusSpec {
                id_prefix: "compo",
                open: st.focus_open,
                format: None,
                genre: None,
                min_rating: 0,
                classical: Some((st.focus_lossless, st.focus_hires)),
            },
            FocusHandlers {
                set_format: |_, _| {},
                set_genre: |_, _| {},
                set_rating: |_, _| {},
                toggle_lossless: Some(|a| a.compositions_view.focus_lossless = !a.compositions_view.focus_lossless),
                toggle_hires: Some(|a| a.compositions_view.focus_hires = !a.compositions_view.focus_hires),
                clear_all: |a| {
                    a.compositions_view.focus_lossless = false;
                    a.compositions_view.focus_hires = false;
                },
            },
            p,
            cx,
        ))
        .child(body)
        .into_any_element()
}
