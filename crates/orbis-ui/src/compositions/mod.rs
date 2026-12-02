pub mod logic;
#[cfg(test)]
mod oracle_tests;
mod recording_row;
mod work_row;

pub use logic::CompositionsViewState;

use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::library_view::{ClassicalKey, ClassicalSnapshot, after_render};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tracks::page_rows::windowed_rows;
use crate::view_controls::{render_focus_chips, render_focus_fav_controls, render_play_shuffle_pill};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use logic::CachedCompositionGroup;
use work_row::{render_work_row, work_row_h};

impl OrbisApp {
    fn work_queue_ids(&self, snap: &ClassicalSnapshot<CachedCompositionGroup>, shuffle_seed: Option<u64>) -> Vec<String> {
        logic::work_queue(&snap.groups, &self.session.reference_recordings, shuffle_seed)
            .into_iter()
            .filter_map(|i| snap.tracks.get(i).map(|t| t.id.clone()))
            .collect()
    }
}

pub fn render_compositions_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.compositions_view;
    let key = ClassicalKey { filter: st.spec(), liked_rev: if st.fav_only { app.liked_rev } else { 0 } };
    after_render(cx, move |pages, cx| pages.compositions.want(key, cx));
    // Until the first grouping lands the page draws no rows and no empty state.
    let snap = app.pages.compositions.get().cloned();
    let groups = snap.as_deref().map_or(&[][..], |s| s.groups.as_slice());
    // Play and shuffle go work by work: one recording each (the pinned reference), movements in order.
    let (snap_play, snap_shuf) = (snap.clone(), snap.clone());
    let can_play = !groups.is_empty();
    let title_key = if st.classical_only { "compositions.title_classical" } else { "compositions.title_all" };
    let toggle_key = if st.classical_only { "compositions.show_all" } else { "compositions.show_classical" };

    let body = match snap.as_deref() {
        None => div().into_any_element(),
        Some(s) if s.groups.is_empty() => div()
            .w_full()
            .py(p.px(68.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(p.px(330.0))
                    .p(p.px(28.0))
                    .rounded(p.r(14.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(p.px(14.0))
                    .child(icon_svg("composition", 28.0 * p.m.zoom, p.subtle))
                    .child(div().text_size(p.text(13.4)).text_color(p.subtle).child(t(loc, "compositions.empty_title")))
                    .child(
                        div()
                            .id("compo-add-music")
                            .h(p.px(38.0))
                            .px(p.px(20.0))
                            .rounded(p.r(999.0))
                            .bg(p.primary_btn)
                            .text_color(p.primary_ink)
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.92))
                            .text_size(p.text(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(loc, "composers.add_music"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.import_library_folders(cx);
                            })),
                    ),
            )
            .into_any_element(),
        Some(snap) => {
            let groups = snap.groups.as_slice();
            let row_h = work_row_h(p) + p.bw();
            let n = groups.len();
            let sel = st.selected.as_deref().and_then(|k| groups.iter().position(|g| g.key == k)).unwrap_or(n);
            let [before, after] = &st.row_windows;
            // Only rows near the viewport are built; the open work is taller, so the lists before and after it window separately.
            let mut list = div()
                .w_full()
                .border_t(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .child(windowed_rows(before, sel, row_h, |i| render_work_row(app, snap, &groups[i], i, p, cx)));
            if sel < n {
                list = list
                    .child(render_work_row(app, snap, &groups[sel], sel, p, cx))
                    .child(windowed_rows(after, n - sel - 1, row_h, |i| render_work_row(app, snap, &groups[sel + 1 + i], sel + 1 + i, p, cx)));
            }
            list.into_any_element()
        }
    };

    div()
        .id("compositions-page")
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
                                            cx.notify();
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
                                    st.focus_open,
                                    st.fav_only,
                                    p,
                                    loc,
                                    |a| a.compositions_view.focus_open = !a.compositions_view.focus_open,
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
                                    move |this| {
                                        let ids = snap_play.as_deref().map(|s| this.work_queue_ids(s, None)).unwrap_or_default();
                                        this.session.shuffle = false;
                                        this.start_queue(ids, 0, t(this.session.locale, "nav.compositions"), None);
                                    },
                                    move |this| {
                                        let seed = crate::library_logic::fresh_shuffle_seed();
                                        let ids = snap_shuf.as_deref().map(|s| this.work_queue_ids(s, Some(seed))).unwrap_or_default();
                                        // Track shuffle would scatter movements; the works are already in random order.
                                        this.session.shuffle = false;
                                        this.start_queue(ids, 0, t(this.session.locale, "nav.compositions"), None);
                                    },
                                    cx,
                                )),
                        ),
                )
                .when(st.focus_open, |el| {
                    el.child(render_focus_chips(
                        "compo",
                        st.focus_lossless,
                        st.focus_hires,
                        p,
                        loc,
                        |a| a.compositions_view.focus_lossless = !a.compositions_view.focus_lossless,
                        |a| a.compositions_view.focus_hires = !a.compositions_view.focus_hires,
                        cx,
                    ))
                }),
        )
        .child(body)
        .into_any_element()
}
