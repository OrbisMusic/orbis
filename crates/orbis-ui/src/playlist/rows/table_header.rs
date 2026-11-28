use super::{COL_HEART_W, COL_IDX_W, COL_LEN_W, COL_OPT_W};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};

pub fn render_playlist_table_header(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    let show_album = app.layout.content_w >= 660.0;
    let show_artist = app.layout.content_w >= 500.0;

    let mut tr_hdr = div()
        .flex_1()
        .min_w(p.px(160.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .text_size(p.text(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.muted)
        .truncate()
        .child(t(loc, "tracks.col_track"));
    tr_hdr.style().flex_grow = Some(2.2);
    let mut art_hdr = div()
        .flex_1()
        .min_w(p.px(100.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .text_size(p.text(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.muted)
        .truncate()
        .child(t(loc, "history.col_artist"));
    art_hdr.style().flex_grow = Some(1.1);
    let mut alb_hdr = div()
        .flex_1()
        .min_w(p.px(110.0))
        .px(p.px(10.0))
        .overflow_hidden()
        .text_size(p.text(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.muted)
        .truncate()
        .child(t(loc, "tracks.col_album"));
    alb_hdr.style().flex_grow = Some(1.25);

    div()
        .w_full()
        .h(p.px(34.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .child(
            div()
                .w(p.px(COL_IDX_W))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .text_size(p.text(12.0))
                .text_color(p.muted)
                .child("#"),
        )
        .child(tr_hdr)
        .child(div().w(p.px(COL_HEART_W)).flex_shrink_0())
        .child(
            div()
                .w(p.px(COL_LEN_W))
                .px(p.px(10.0))
                .flex_shrink_0()
                .text_size(p.text(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.muted)
                .child(t(loc, "tracks.col_length")),
        )
        .when(show_artist, |el| el.child(art_hdr))
        .when(show_album, |el| el.child(alb_hdr))
        .child(div().w(p.px(COL_OPT_W)).flex_shrink_0())
        .into_any_element()
}
