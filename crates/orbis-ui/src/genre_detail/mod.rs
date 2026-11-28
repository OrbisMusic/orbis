mod bio;
mod cards;
mod empty;
mod hero;

use crate::i18n::t;
use crate::library_logic::GenreGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use bio::render_bio_block;
use cards::render_album_cards;
use empty::render_empty_import;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div};
use hero::render_hero;

pub fn render_genre_detail(
    app: &OrbisApp,
    group: &GenreGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let has_tracks = !group.tracks.is_empty();

    let mut page = div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(22.0))
        .child(render_hero(app, group, p, cx))
        .child(render_bio_block(app, group, p, cx));

    if has_tracks {
        let album_cards = render_album_cards(app, group, p, cx);

        let show_album_col = app.layout.show_track_row_album();
        let mut track_rows = Vec::with_capacity(group.tracks.len());
        for tr in &group.tracks {
            track_rows.push(render_track_row(
                tr,
                &format!("g-tr-{}", tr.id),
                None,
                is_live && tr.id == cur_id,
                show_album_col,
                p,
                cx,
            ));
        }

        page = page
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(12.0))
                    .child(
                        div()
                            .text_size(p.text(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child(t(loc, "nav.albums")),
                    )
                    .child(div().flex().gap(p.px(14.0)).children(album_cards)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(10.0))
                    .child(
                        div()
                            .text_size(p.text(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child(t(loc, "nav.tracks")),
                    )
                    .child(
                        div()
                            .border_t(p.bw())
                            .border_color(p.edge)
                            .children(track_rows),
                    ),
            );
    } else {
        page = page.child(render_empty_import(app, group, p, cx));
    }

    page.into_any_element()
}
