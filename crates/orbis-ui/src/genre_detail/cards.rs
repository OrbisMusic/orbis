use crate::cover::{corner_mask, render_cover_fill};
use crate::library_logic::{GenreGroup, group_albums_refs};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, rgba,
};

pub(super) fn render_album_cards(
    app: &OrbisApp,
    group: &GenreGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let z = p.m.zoom;
    let albums = group_albums_refs(&group.tracks);
    let r10 = f32::from(p.r(10.0));
    let alb_cols = app.layout.genre_detail_cols();
    let alb_h = app.layout.album_card_h(alb_cols, 14.0).min(168.0);
    let mut album_cards: Vec<AnyElement> = albums
        .iter()
        .take(alb_cols)
        .map(|grp| {
            let lead = grp.lead;
            let tid = lead.id.clone();
            div()
                .id(SharedString::from(format!("g-alb-{tid}")))
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(p.px(alb_h))
                        .rounded(p.r(10.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .child(render_cover_fill(
                            lead.cover_path.as_deref(),
                            &lead.id,
                            54.0 * z,
                            r10,
                        ))
                        .child(corner_mask(r10, p.canvas))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(p.r(10.0))
                                .border(p.bw())
                                .border_color(rgba(0xffffff18))
                                .hover(|s| s.border_color(p.accent)),
                        ),
                )
                .child(
                    div()
                        .mt(p.px(8.0))
                        .text_size(p.text(13.6))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(lead.album.clone()),
                )
                .child(
                    div()
                        .mt(p.px(2.0))
                        .text_size(p.text(12.0))
                        .text_color(p.muted)
                        .truncate()
                        .child(lead.artist.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::AlbumDetail(tid.clone()));
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
    if !album_cards.is_empty() && album_cards.len() < alb_cols {
        album_cards.resize_with(alb_cols, || {
            div().flex_1().min_w(p.px(0.0)).into_any_element()
        });
    }
    album_cards
}
