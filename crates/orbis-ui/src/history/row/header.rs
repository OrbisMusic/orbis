use super::{COL_COVER_SLOT_W, COL_OPT_W, history_col_flags};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

pub fn render_history_table_header(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    let (show_artist, show_album, played_w, prog_w, track_min) =
        history_col_flags(app.layout.content_w);

    let mut track_hdr = div()
        .flex_1()
        .min_w(p.px(track_min))
        .pr(p.px(10.0))
        .overflow_hidden()
        .flex()
        .items_center()
        .child(div().w(p.px(COL_COVER_SLOT_W)).flex_shrink_0())
        .child(
            div()
                .min_w(px(0.0))
                .text_size(p.text(12.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .truncate()
                .child(t(loc, "history.col_track")),
        );
    track_hdr.style().flex_grow = Some(2.2);

    let mut artist_hdr = div()
        .flex_1()
        .min_w(p.px(110.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .text_size(p.text(12.2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.muted)
        .truncate()
        .child(t(loc, "history.col_artist"));
    artist_hdr.style().flex_grow = Some(1.1);

    let mut album_hdr = div()
        .flex_1()
        .min_w(p.px(120.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .text_size(p.text(12.2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.muted)
        .truncate()
        .child(t(loc, "history.col_album"));
    album_hdr.style().flex_grow = Some(1.3);

    div()
        .w_full()
        .h(p.px(36.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .child(
            div()
                .w(p.px(played_w))
                .pr(p.px(10.0))
                .flex_shrink_0()
                .overflow_hidden()
                .text_size(p.text(12.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .truncate()
                .child(t(loc, "history.col_played")),
        )
        .child(track_hdr)
        .child(div().w(p.px(prog_w)).flex_shrink_0())
        .when(show_artist, |el| el.child(artist_hdr))
        .when(show_album, |el| el.child(album_hdr))
        .child(div().w(p.px(COL_OPT_W)).flex_shrink_0())
        .into_any_element()
}
