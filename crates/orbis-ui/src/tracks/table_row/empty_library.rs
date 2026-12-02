use super::super::state::TableScope;
use super::super::table_header::{
    COL_ALBUM_GROW, COL_ARTIST_GROW, COL_FMT_W, COL_GENRE_W, COL_HEART_W, COL_IDX_W, COL_LEN_W, COL_OPT_W, COL_PLAYS_W, COL_RATING_W, COL_TRACK_GROW,
};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::skeleton::{skeleton_bar_pct, skeleton_bar_px, skeleton_box, skeleton_fade_list};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div};

/// Skeleton bar widths (percent) for the faded rows under the table header.
const SKELETON_ROWS: [(f32, f32, f32); 5] = [(58.0, 70.0, 55.0), (42.0, 50.0, 80.0), (66.0, 62.0, 40.0), (50.0, 76.0, 66.0), (38.0, 45.0, 58.0)];

/// Empty library hero card placed above the tracks table.
pub fn render_empty_library_card(p: Palette, app: &OrbisApp, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let card = div()
        .w_full()
        .flex()
        .items_center()
        .gap(p.px(44.0))
        .px(p.px(40.0))
        .py(p.px(30.0))
        .rounded(p.r(22.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .child(orbit(p, "music-2"))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .max_w(p.px(600.0))
                .flex()
                .flex_col()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .text_size(p.text(11.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent_ink)
                        .child(div().size(p.px(7.0)).rounded(p.r(999.0)).bg(p.accent))
                        .child(t(loc, "nav.tracks").to_uppercase()),
                )
                .child(div().text_size(p.text(30.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, "tracks.empty_title")))
                .child(div().text_size(p.text(15.0)).line_height(p.px(24.0)).text_color(p.muted).child(t(loc, "tracks.empty_body")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .mt(p.px(8.0))
                        .child(
                            action("tracks-empty-cta", "download", t(loc, "nav.import_music"), true, p)
                                .on_click(cx.listener(|this, _, _, cx| this.import_library_folders(cx))),
                        )
                        .child(
                            action("tracks-empty-choose", "folder", t(loc, "tracks.choose_folder"), false, p)
                                .on_click(cx.listener(|this, _, _, cx| this.add_library_folders(cx))),
                        ),
                ),
        );
    div().w_full().pt(p.px(8.0)).pb(p.px(18.0)).child(card).into_any_element()
}

/// Column-aligned skeleton rows rendered inside the tracks table when the library is empty.
pub fn render_empty_library_skeleton(app: &OrbisApp, p: Palette) -> AnyElement {
    let cols = app.layout.tracks_visible_cols(app.table_view(TableScope::Library).columns);
    let (track_min, artist_min, album_min) = app.layout.tracks_flex_mins();

    let rows = SKELETON_ROWS.iter().map(move |&(title_w, artist_w, album_w)| {
        let track_cell = div()
            .flex_1()
            .min_w(p.px(track_min))
            .px(p.px(10.0))
            .flex()
            .items_center()
            .gap(p.px(14.0))
            .overflow_hidden()
            .child(skeleton_box(p).size(p.px(44.0)).rounded(p.r(6.0)).flex_shrink_0())
            .child(div().flex_1().min_w(p.px(0.0)).child(skeleton_bar_pct(title_w, 10.0, p)));
        let heart_cell =
            div().w(p.px(COL_HEART_W)).flex_shrink_0().flex().items_center().justify_center().child(skeleton_box(p).size(p.px(14.0)).rounded(p.r(999.0)));
        let mut title_group = div().flex_1().flex_basis(p.px(COL_HEART_W)).min_w(p.px(track_min + COL_HEART_W)).h_full().flex().items_center();
        title_group.style().flex_grow = Some(COL_TRACK_GROW);
        let title_group = title_group.child(track_cell).child(heart_cell);

        div()
            .w_full()
            .h(p.px(62.0))
            .py(p.px(8.0))
            .border_b(p.bw())
            .border_color(p.row_border)
            .flex()
            .items_center()
            .when(cols.index, |el| {
                el.child(div().w(p.px(COL_IDX_W)).h_full().flex_shrink_0().flex().items_center().justify_center().child(skeleton_bar_px(14.0, 8.0, p)))
            })
            .child(title_group)
            .when(cols.length, |el| el.child(div().w(p.px(COL_LEN_W)).px(p.px(10.0)).flex_shrink_0().child(skeleton_bar_px(34.0, 8.0, p))))
            .when(cols.artist, |el| el.child(flex_skeleton_cell(artist_min, COL_ARTIST_GROW, artist_w, p)))
            .when(cols.album, |el| el.child(flex_skeleton_cell(album_min, COL_ALBUM_GROW, album_w, p)))
            .when(cols.format, |el| el.child(div().w(p.px(COL_FMT_W)).px(p.px(10.0)).flex_shrink_0().child(skeleton_bar_px(64.0, 8.0, p))))
            .when(cols.genre, |el| el.child(div().w(p.px(COL_GENRE_W)).px(p.px(10.0)).flex_shrink_0().child(skeleton_bar_px(68.0, 8.0, p))))
            .when(cols.rating, |el| el.child(div().w(p.px(COL_RATING_W)).px(p.px(8.0)).flex_shrink_0().child(skeleton_bar_px(56.0, 8.0, p))))
            .when(cols.plays, |el| {
                el.child(div().w(p.px(COL_PLAYS_W)).px(p.px(10.0)).flex_shrink_0().flex().justify_end().child(skeleton_bar_px(24.0, 8.0, p)))
            })
            .child(div().w(p.px(COL_OPT_W)).flex_shrink_0())
            .into_any_element()
    });
    div().w_full().pb(p.px(36.0)).child(skeleton_fade_list(rows, p)).into_any_element()
}

fn flex_skeleton_cell(min_w: f32, grow: f32, pct: f32, p: Palette) -> gpui::Div {
    let mut cell = div().flex_1().min_w(p.px(min_w)).px(p.px(10.0)).overflow_hidden().child(skeleton_bar_pct(pct, 9.0, p));
    cell.style().flex_grow = Some(grow);
    cell
}

pub(crate) fn action(id: &'static str, icon: &'static str, label: impl IntoElement, primary: bool, p: Palette) -> gpui::Stateful<gpui::Div> {
    let (bg, fg) = if primary { (p.accent, p.primary_ink) } else { (gpui::rgba(0), p.ink) };
    div()
        .id(id)
        .h(p.px(44.0))
        .px(p.px(22.0))
        .gap(p.px(8.0))
        .rounded(p.r(999.0))
        .bg(bg)
        .text_color(fg)
        .when(!primary, |d| d.border(p.bw()).border_color(p.edge))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(p.text(14.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon_svg(icon, 15.0 * p.m.zoom, fg))
        .child(label)
}

/// Two rings around a planet carrying the note, with one satellite.
pub(crate) fn orbit(p: Palette, icon: &'static str) -> impl IntoElement {
    let ring = |d: f32, c: Rgba| {
        div().absolute().top(p.px((200.0 - d) / 2.0)).left(p.px((200.0 - d) / 2.0)).size(p.px(d)).rounded(p.r(999.0)).border(p.bw()).border_color(c)
    };
    div()
        .relative()
        .flex_shrink_0()
        .size(p.px(200.0))
        .child(ring(190.0, p.row_border))
        .child(ring(110.0, p.edge))
        .child(div().absolute().top(p.px(4.0)).left(p.px(94.0)).size(p.px(12.0)).rounded(p.r(999.0)).bg(p.accent))
        .child(
            div()
                .absolute()
                .top(p.px(68.0))
                .left(p.px(68.0))
                .size(p.px(64.0))
                .rounded(p.r(999.0))
                .bg(p.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg(icon, 28.0 * p.m.zoom, p.primary_ink)),
        )
}
