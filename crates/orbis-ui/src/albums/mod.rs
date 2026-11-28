mod grid;
mod toolbar;

use crate::album_detail::render_album_detail;
use crate::album_logic::filter_and_sort_grouped;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div,
};
use grid::render_grid_body;
use toolbar::{render_play_pill, render_toolbar};

pub fn render_albums_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let all_albums = group_albums(&app.tracks);
    if let Some(selected_key) = app.selected_album.as_deref()
        && let Some(grp) = all_albums.iter().find(|g| g.key == selected_key)
    {
        return render_album_detail(app, grp, p, cx);
    }

    let loc = app.session.locale;
    let total_n = all_albums.len();
    let albums = filter_and_sort_grouped(
        all_albums,
        &app.session.liked,
        app.album_fav_only,
        &app.album_filter,
        app.album_sort,
    );
    let visible_ids: Vec<String> = albums
        .iter()
        .flat_map(|g| g.tracks.iter().map(|t| t.id.clone()))
        .collect();
    let count_arg = if albums.len() == total_n {
        total_n.to_string()
    } else {
        format!("{} / {}", albums.len(), total_n)
    };
    let count_text = tf(loc, "shelf.albums_count", &[("n", &count_arg)]);

    let play_pill = render_play_pill(visible_ids, app, p, cx);
    let toolbar = render_toolbar(app, p, cx);
    let grid_body = render_grid_body(app, albums, p, cx);

    div()
        .id("albums-page")
        .flex_1()
        .min_h(p.px(0.0))
        .w_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_shrink_0()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(18.0))
                .flex()
                .flex_col()
                .items_start()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "albums.title")),
                        )
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child("."),
                        ),
                )
                .child(
                    div()
                        .mt(p.px(4.0))
                        .text_size(p.text(12.8))
                        .text_color(p.muted)
                        .child(count_text),
                )
                .child(play_pill),
        )
        .child(div().flex_shrink_0().child(toolbar))
        .child(grid_body)
        .into_any_element()
}
