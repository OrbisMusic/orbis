use super::super::state::{TrackFilterColumn, TrackSortColumn, TracksViewState};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};

pub(super) fn simple_sort_header(
    id: &'static str,
    label: &'static str,
    col: TrackSortColumn,
    st: &TracksViewState,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> gpui::Stateful<gpui::Div> {
    let active = st.sort_col == col;
    div()
        .id(id)
        .h(p.px(28.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .border_r(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(p.px(4.0))
        .cursor_pointer()
        .text_size(p.text(12.2))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active { p.accent } else { p.muted })
        .hover(|s| s.text_color(p.ink))
        .child(div().min_w(px(0.0)).truncate().child(label))
        .when(active, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .text_size(p.text(9.5))
                    .text_color(p.accent)
                    .child(if st.sort_asc { "▴" } else { "▾" }),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tracks_view.toggle_sort(col);
            this.tracks_view.close_popovers();
            this.tracks_view.active_search = None;
            cx.notify();
        }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn filterable_header(
    app: &OrbisApp,
    id: &'static str,
    label: &'static str,
    sort_col: TrackSortColumn,
    filter_col: TrackFilterColumn,
    min_w: f32,
    grow: f32,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> gpui::Div {
    let z = p.m.zoom;
    let st = &app.tracks_view;
    let is_sorted = st.sort_col == sort_col;
    let is_editing = st.active_search == Some(filter_col);
    let query = st.query_for(filter_col);
    let has_query = !query.trim().is_empty();

    let mut cell = if is_editing {
        let placeholder = t(app.session.locale, "tracks.filter_placeholder");
        div()
            .flex_1()
            .min_w(p.px(min_w))
            .px(p.px(6.0))
            .overflow_hidden()
            .flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(p.px(30.0))
                    .px(p.px(8.0))
                    .rounded(p.r(7.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.accent)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon_svg("search", 13.0 * z, p.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(p.text(12.2))
                                    .text_color(if query.is_empty() { p.muted } else { p.ink })
                                    .truncate()
                                    .child(if query.is_empty() {
                                        placeholder.to_string()
                                    } else {
                                        query.to_string()
                                    }),
                            )
                            .child(
                                div()
                                    .ml(p.px(1.0))
                                    .w(p.px(1.5))
                                    .h(p.px(13.0))
                                    .bg(p.accent)
                                    .flex_shrink_0(),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-clr")))
                            .size(p.px(20.0))
                            .rounded(p.r(999.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("x", 12.0 * z, p.subtle))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.tracks_view.query_mut(filter_col).clear();
                                this.tracks_view.active_search = None;
                                cx.notify();
                            })),
                    ),
            )
    } else {
        div()
            .flex_1()
            .min_w(p.px(min_w))
            .h(p.px(28.0))
            .px(p.px(10.0))
            .overflow_hidden()
            .border_r(p.bw())
            .border_color(p.row_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(6.0))
            .child(
                div()
                    .id(SharedString::from(format!("{id}-sort")))
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .items_center()
                    .gap(p.px(4.0))
                    .cursor_pointer()
                    .text_size(p.text(12.2))
                    .font_weight(if is_sorted {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if is_sorted { p.accent } else { p.muted })
                    .hover(|s| s.text_color(p.ink))
                    .child(div().min_w(px(0.0)).truncate().child(label))
                    .when(is_sorted, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .text_size(p.text(9.5))
                                .text_color(p.accent)
                                .child(if st.sort_asc { "▴" } else { "▾" }),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tracks_view.toggle_sort(sort_col);
                        this.tracks_view.close_popovers();
                        this.tracks_view.active_search = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-find")))
                    .size(p.px(24.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .bg(if has_query {
                        p.active_glass
                    } else {
                        rgba(0x00000000)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg(
                        "search",
                        13.5 * z,
                        if has_query { p.accent } else { p.subtle },
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.tracks_view.close_popovers();
                        this.tracks_view.active_search = Some(filter_col);
                        cx.notify();
                    })),
            )
    };
    cell.style().flex_grow = Some(grow);
    cell
}
