use super::super::state::FavoriteAlbum;
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::play_morph::play_pause_icon;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px, rgba,
};

pub fn render_albums_section(
    app: &OrbisApp,
    albums: &[FavoriteAlbum<'_>],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let cols = app.layout.album_cols();
    let gap = if app.layout.content_w < 640.0 {
        12.0
    } else {
        18.0
    };
    let card_h = app.layout.album_card_h(cols, gap);

    let rows: Vec<AnyElement> = albums
        .chunks(cols)
        .enumerate()
        .map(|(r_idx, chunk)| {
            let mut cards: Vec<AnyElement> = chunk
                .iter()
                .enumerate()
                .map(|(c_idx, alb)| {
                    let lead = alb.lead;
                    let key = alb.key.clone();
                    let ids = alb.track_ids.clone();
                    let album_name = lead.album.clone();
                    let playing = is_live && alb.track_ids.iter().any(|id| id == cur_id);
                    div()
                        .id(SharedString::from(format!("fav-alb-{r_idx}-{c_idx}")))
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .cursor_pointer()
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .h(p.px(card_h))
                                .rounded(p.r(10.0))
                                .overflow_hidden()
                                .bg(p.card)
                                .child(render_cover_fill(
                                    lead.cover_path.as_deref(),
                                    &lead.id,
                                    56.0 * z,
                                    f32::from(p.r(10.0)),
                                ))
                                .child(corner_mask(f32::from(p.r(10.0)), p.canvas))
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(p.r(10.0))
                                        .border(p.bw())
                                        .border_color(rgba(0xffffff18))
                                        .hover(|s| s.border_color(p.accent)),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .top(p.px(8.0))
                                        .left(p.px(8.0))
                                        .px(p.px(7.5))
                                        .py(p.px(2.5))
                                        .rounded(p.r(999.0))
                                        .bg(rgba(0x0c0b12b8))
                                        .border(p.bw())
                                        .border_color(rgba(0xffffff22))
                                        .flex()
                                        .items_center()
                                        .gap(p.px(4.0))
                                        .child(icon_svg("heart-fill", 10.0 * z, p.accent))
                                        .child(
                                            div()
                                                .text_size(p.text(10.4))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgba(0xf4f2f8ee))
                                                .child(alb.liked_count.to_string()),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "fav-alb-play-{r_idx}-{c_idx}"
                                        )))
                                        .absolute()
                                        .right(p.px(10.0))
                                        .bottom(p.px(10.0))
                                        .size(p.px(34.0))
                                        .rounded(p.r(999.0))
                                        .bg(p.accent)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .hover(|s| s.opacity(0.9))
                                        .child(play_pause_icon(
                                            SharedString::from(format!(
                                                "fav-alb-morph-{r_idx}-{c_idx}"
                                            )),
                                            playing,
                                            15.0 * z,
                                            p.primary_ink,
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            let is_cur = this
                                                .current_track()
                                                .is_some_and(|c| ids.iter().any(|id| id == &c.id));
                                            if is_cur {
                                                this.toggle_play();
                                            } else {
                                                this.start_queue(
                                                    ids.clone(),
                                                    0,
                                                    album_name.clone(),
                                                    None,
                                                );
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .mt(p.px(9.0))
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
                            this.favorites_view.filter_active = false;
                            this.selected_album = Some(key.clone());
                            this.nav = ActiveNav::Albums;
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            cards.resize_with(cols, || div().flex_1().min_w(px(0.0)).into_any_element());
            div()
                .w_full()
                .flex()
                .gap(p.px(gap))
                .children(cards)
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .children(rows)
        .into_any_element()
}
