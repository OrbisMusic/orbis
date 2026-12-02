use super::HDR_GROUP;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::format_popover::render_format_select_popover;
use crate::tracks::state::{TableScope, TrackFilterColumn, TrackSortColumn, TracksPopover, TracksViewState};
use gpui::{Context, FontWeight, InteractiveElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba};

pub(super) fn simple_sort_header(
    scope: TableScope,
    id: &'static str,
    label: &'static str,
    col: TrackSortColumn,
    st: &TracksViewState,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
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
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if active { p.accent } else { p.muted })
        .hover(|s| s.text_color(p.ink))
        .child(div().min_w(p.px(0.0)).truncate().child(label))
        .when(active, |el| el.child(div().flex_shrink_0().text_size(p.text(9.5)).text_color(p.accent).child(if st.sort_asc { "▴" } else { "▾" })))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.table_view_mut(scope).toggle_sort(col);
            this.table_view_mut(scope).close_popovers();
            this.table_view_mut(scope).active_search = None;
            this.invalidate(crate::region_views::Dirty::Pages, cx);
        }))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn filterable_header(
    scope: TableScope,
    app: &OrbisApp,
    id: &'static str,
    label: &'static str,
    sort_col: TrackSortColumn,
    filter_col: TrackFilterColumn,
    min_w: f32,
    grow: f32,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let st = app.table_view(scope);
    let is_sorted = st.sort_col == sort_col;
    let is_editing = st.active_search == Some(filter_col);
    let query = st.query_for(filter_col);
    let has_query = !query.trim().is_empty();

    // Same box in both states (size, border); only padding/content swap, so toggling search never reflows the header.
    let base = div().flex_1().min_w(p.px(min_w)).h(p.px(28.0)).overflow_hidden().border_r(p.bw()).border_color(p.row_border).flex().items_center();
    let mut cell = if is_editing {
        let placeholder = t(app.session.locale, "tracks.filter_placeholder");
        base.px(p.px(4.0)).child(
            div()
                // pl: 4 (cell) + 1 (border) + 5 = 10 = label inset, so the text starts where the label was;
                // pr puts ✕ where the search button sat.
                .w_full()
                .h_full()
                .pl(p.px(5.0))
                .pr(p.px(1.0))
                .rounded(p.r(7.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.accent)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(crate::text_field::field_text(query, placeholder, true, 13.0, p).text_size(p.text(12.2)))
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-clr")))
                        .icon_tip(t(app.session.locale, "tracks.clear_filters"), p)
                        .size(p.px(20.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 12.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.table_view_mut(scope).query_mut(filter_col).clear();
                            this.table_view_mut(scope).active_search = None;
                            this.invalidate(crate::region_views::Dirty::Pages, cx);
                        })),
                ),
        )
    } else {
        base.pl(p.px(10.0))
            .pr(p.px(4.0))
            .justify_between()
            .gap(p.px(6.0))
            .child(
                div()
                    .id(SharedString::from(format!("{id}-sort")))
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .items_center()
                    .gap(p.px(4.0))
                    .cursor_pointer()
                    .text_size(p.text(12.2))
                    .font_weight(if is_sorted { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(if is_sorted { p.accent } else { p.muted })
                    .hover(|s| s.text_color(p.ink))
                    .child(div().min_w(p.px(0.0)).truncate().child(label))
                    .when(is_sorted, |el| {
                        el.child(div().flex_shrink_0().text_size(p.text(9.5)).text_color(p.accent).child(if st.sort_asc { "▴" } else { "▾" }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.table_view_mut(scope).toggle_sort(sort_col);
                        this.table_view_mut(scope).close_popovers();
                        this.table_view_mut(scope).active_search = None;
                        this.invalidate(crate::region_views::Dirty::Pages, cx);
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-find")))
                    .icon_tip(t(app.session.locale, "albums.filter"), p)
                    .size(p.px(24.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .bg(if has_query { p.active_glass } else { rgba(0x00000000) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    // Slot stays reserved (opacity, not removal) so showing it never shifts the header.
                    .when(!has_query, |el| el.opacity(0.0).group_hover(HDR_GROUP, |s| s.opacity(1.0)))
                    .child(icon_svg("search", 13.5 * p.m.zoom, if has_query { p.accent } else { p.subtle }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.table_view_mut(scope).close_popovers();
                        this.table_view_mut(scope).active_search = Some(filter_col);
                        this.invalidate(crate::region_views::Dirty::Pages, cx);
                    })),
            )
    };
    cell.style().flex_grow = Some(grow);
    cell
}

pub(super) fn format_header(scope: TableScope, app: &OrbisApp, width: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Div {
    let st = app.table_view(scope);
    let is_sorted = st.sort_col == TrackSortColumn::Format;
    let has_fmt = st.focus_format.is_some();
    let pop_open = st.popover == Some(TracksPopover::FormatSelect);
    div()
        .relative()
        .w(p.px(width))
        .h(p.px(28.0))
        .flex_shrink_0()
        .border_r(p.bw())
        .border_color(p.row_border)
        .pl(p.px(10.0))
        .pr(p.px(4.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(4.0))
        .child(
            div()
                .id("hdr-fmt-sort")
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(4.0))
                .cursor_pointer()
                .text_size(p.text(12.2))
                .font_weight(if is_sorted { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(if is_sorted { p.accent } else { p.muted })
                .hover(|s| s.text_color(p.ink))
                .child(div().min_w(p.px(0.0)).truncate().child(t(app.session.locale, "tracks.col_format")))
                .when(is_sorted, |el| {
                    el.child(div().flex_shrink_0().text_size(p.text(9.5)).text_color(p.accent).child(if st.sort_asc { "▴" } else { "▾" }))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.table_view_mut(scope).toggle_sort(TrackSortColumn::Format);
                    this.table_view_mut(scope).close_popovers();
                    this.table_view_mut(scope).active_search = None;
                    this.invalidate(crate::region_views::Dirty::Pages, cx);
                })),
        )
        .child(
            div()
                .id("hdr-fmt-find")
                .icon_tip(t(app.session.locale, "albums.filter"), p)
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .bg(if has_fmt || pop_open { p.active_glass } else { rgba(0x00000000) })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .when(!has_fmt && !pop_open, |el| el.opacity(0.0).group_hover(HDR_GROUP, |s| s.opacity(1.0)))
                .child(icon_svg("search", 13.5 * p.m.zoom, if has_fmt || pop_open { p.accent } else { p.subtle }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let tv = this.table_view_mut(scope);
                    tv.active_search = None;
                    tv.format_search.clear();
                    tv.toggle_popover(TracksPopover::FormatSelect);
                    this.invalidate(crate::region_views::Dirty::Pages, cx);
                })),
        )
        .when(pop_open, |el| el.child(render_format_select_popover(scope, app, p, cx)))
}
