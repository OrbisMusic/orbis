use super::popover::render_columns_popover;
use super::state::{TableScope, TrackFilterColumn, TrackSortColumn, TracksPopover, TracksViewState};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::*, rgba,
};

pub const COL_IDX_W: f32 = 50.0;
pub const COL_TRACK_GROW: f32 = 2.2;
pub const COL_HEART_W: f32 = 42.0;
pub const COL_LEN_W: f32 = 88.0;
pub const COL_ARTIST_GROW: f32 = 1.1;
pub const COL_ALBUM_GROW: f32 = 1.25;
pub const COL_FMT_W: f32 = 136.0;
pub const COL_GENRE_W: f32 = 124.0;
pub const COL_RATING_W: f32 = 100.0;
pub const COL_PLAYS_W: f32 = 64.0;
pub const COL_OPT_W: f32 = 140.0;
/// Header hover group: per-column search buttons only show while the header is hovered.
const HDR_GROUP: &str = "tracks-hdr";

pub fn render_table_header(scope: TableScope, app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = app.table_view(scope);
    let cols = app.layout.tracks_visible_cols(st.columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();
    let gear_open = st.popover == Some(TracksPopover::Columns);

    let track_hdr = filterable_header(
        scope,
        app,
        "hdr-track",
        t(loc, "tracks.col_track"),
        TrackSortColumn::Title,
        TrackFilterColumn::Title,
        track_min,
        COL_TRACK_GROW,
        p,
        cx,
    );
    let artist_hdr = filterable_header(
        scope,
        app,
        "hdr-artist",
        t(loc, "tracks.col_artist"),
        TrackSortColumn::Artist,
        TrackFilterColumn::Artist,
        artist_min,
        COL_ARTIST_GROW,
        p,
        cx,
    );
    let album_hdr = filterable_header(
        scope,
        app,
        "hdr-album",
        t(loc, "tracks.col_album"),
        TrackSortColumn::Album,
        TrackFilterColumn::Album,
        album_min,
        COL_ALBUM_GROW,
        p,
        cx,
    );

    // Title + heart share one column (one divider). flex_basis = heart width so it splits free space exactly like the rows.
    let mut title_group = div()
        .flex_1()
        .flex_basis(p.px(COL_HEART_W))
        .min_w(p.px(track_min + COL_HEART_W))
        .h(p.px(28.0))
        .border_r(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        // Header spans the heart column too, so the search icon/field reach the divider.
        .child(track_hdr.border_r_0());
    title_group.style().flex_grow = Some(COL_TRACK_GROW);

    div()
        .id("tracks-hdr")
        .group(HDR_GROUP)
        .w_full()
        .h(p.px(40.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .when(cols.index, |el| {
            el.child(simple_sort_header(scope, "hdr-idx", "#", TrackSortColumn::Index, st, p, cx).w(p.px(COL_IDX_W)).flex_shrink_0().justify_center())
        })
        .child(title_group)
        .when(cols.length, |el| {
            el.child(simple_sort_header(scope, "hdr-len", t(loc, "tracks.col_length"), TrackSortColumn::Duration, st, p, cx).w(p.px(COL_LEN_W)).flex_shrink_0())
        })
        .when(cols.artist, |el| el.child(artist_hdr))
        .when(cols.album, |el| el.child(album_hdr))
        .when(cols.format, |el| {
            el.child(simple_sort_header(scope, "hdr-fmt", t(loc, "tracks.col_format"), TrackSortColumn::Format, st, p, cx).w(p.px(COL_FMT_W)).flex_shrink_0())
        })
        .when(cols.genre, |el| {
            el.child(simple_sort_header(scope, "hdr-genre", t(loc, "tracks.col_genre"), TrackSortColumn::Genre, st, p, cx).w(p.px(COL_GENRE_W)).flex_shrink_0())
        })
        .when(cols.rating, |el| {
            el.child(
                simple_sort_header(scope, "hdr-rating", t(loc, "tracks.col_rating"), TrackSortColumn::Rating, st, p, cx).w(p.px(COL_RATING_W)).flex_shrink_0(),
            )
        })
        .when(cols.plays, |el| {
            el.child(
                simple_sort_header(scope, "hdr-plays", t(loc, "tracks.col_plays"), TrackSortColumn::Plays, st, p, cx)
                    .w(p.px(COL_PLAYS_W))
                    .flex_shrink_0()
                    .justify_end(),
            )
        })
        .child(
            div()
                .relative()
                .w(p.px(COL_OPT_W))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("tracks-cols-btn")
                        .icon_tip(t(loc, "tip.columns"), p)
                        .size(p.px(28.0))
                        .rounded(p.r(999.0))
                        .bg(if gear_open { p.active_glass } else { rgba(0x00000000) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(icon_svg("settings", 15.0 * p.m.zoom, if gear_open { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.table_view_mut(scope).active_search = None;
                            this.table_view_mut(scope).toggle_popover(TracksPopover::Columns);
                            cx.notify();
                        })),
                )
                .when(gear_open, |el| el.child(render_columns_popover(scope, app, p, cx))),
        )
        .into_any_element()
}

fn simple_sort_header(
    scope: TableScope,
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
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(if active { p.accent } else { p.muted })
        .hover(|s| s.text_color(p.ink))
        .child(div().min_w(p.px(0.0)).truncate().child(label))
        .when(active, |el| el.child(div().flex_shrink_0().text_size(p.text(9.5)).text_color(p.accent).child(if st.sort_asc { "▴" } else { "▾" })))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.table_view_mut(scope).toggle_sort(col);
            this.table_view_mut(scope).close_popovers();
            this.table_view_mut(scope).active_search = None;
            cx.notify();
        }))
}

#[allow(clippy::too_many_arguments)]
fn filterable_header(
    scope: TableScope,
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
                            cx.notify();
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
                        cx.notify();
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
                        cx.notify();
                    })),
            )
    };
    cell.style().flex_grow = Some(grow);
    cell
}
