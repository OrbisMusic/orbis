use super::state::liked_album;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::library_view::after_render;
use crate::play_morph::play_pause_icon;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::page_rows;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

/// The liked albums grid, read a screenful of cards at a time; a card whose row or lead track has not landed draws a
/// blank of the same size.
pub fn render_albums_section(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let src = &app.pages.user.liked_albums;
    let total = usize::try_from(src.total().unwrap_or(0)).unwrap_or(usize::MAX);
    // The playing track's album key, when it is one of the liked tracks.
    let live_album = app.current_track().filter(|c| app.is_playing() && app.is_liked(&c.id)).map(|c| c.cluster_key());
    let cols = app.layout.album_cols().max(1);
    let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
    let card_h = app.layout.album_card_h(cols, gap);

    // Cover + 9px + 2px margins + 20px row gap, plus the title and artist lines (font-scaled, line-height 1.618).
    let row_h = p.px(card_h + 31.0) + p.text((13.6 + 12.0) * 1.618);
    let rows_n = total.div_ceil(cols);
    let (top, vh) = app.favorites_view.albums_window.get();
    let visible = page_rows::row_range(top, vh, f32::from(row_h), rows_n);
    let wanted = visible.start * cols..(visible.end * cols).min(total);
    let leads: Vec<String> = wanted.clone().filter_map(|i| src.row(i as u64)).map(|g| g.lead_id.clone()).collect();
    let range = wanted.start as u64..wanted.end as u64;
    after_render(cx, move |pages, cx| {
        pages.user.liked_albums.want(range, cx);
        for id in &leads {
            pages.cache.get(id, cx);
        }
    });
    page_rows::windowed_rows(&app.favorites_view.albums_window, rows_n, row_h, |r_idx| {
        let mut cards: Vec<AnyElement> = (r_idx * cols..((r_idx + 1) * cols).min(total))
            .enumerate()
            .map(|(c_idx, i)| {
                let Some(g) = src.row(i as u64) else { return div().flex_1().min_w(p.px(0.0)).h(p.px(card_h)).into_any_element() };
                let lead = app.pages.cache.cached(&g.lead_id);
                let (key, album_name) = (g.key.clone(), g.name.clone());
                let playing = live_album.as_deref() == Some(g.key.as_str());
                div()
                    .id(SharedString::from(format!("fav-alb-{r_idx}-{c_idx}")))
                    .group("fav-alb-card")
                    .flex_1()
                    .min_w(p.px(0.0))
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
                            .when_some(lead, |el, lead| el.child(render_track_cover(lead, p.r(10.0))))
                            .child(
                                div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent)),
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
                                    .child(icon_svg("heart-fill", 10.0 * p.m.zoom, p.accent))
                                    .child(
                                        div()
                                            .text_size(p.text(10.4))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgba(0xf4f2f8ee))
                                            .child(g.track_count.to_string()),
                                    ),
                            )
                            .child({
                                let (play_key, play_name) = (key.clone(), album_name.clone());
                                div()
                                    .id(SharedString::from(format!("fav-alb-play-{r_idx}-{c_idx}")))
                                    .icon_tip(t(app.session.locale, if playing { "hero.pause" } else { "hero.play" }), p)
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
                                    .when(!playing, |el| el.opacity(0.0).group_hover("fav-alb-card", |s| s.opacity(1.0)))
                                    .child(play_pause_icon(SharedString::from(format!("fav-alb-morph-{r_idx}-{c_idx}")), playing, 15.0, p.primary_ink))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let is_cur = this.current_track().is_some_and(|c| c.cluster_key() == play_key && this.is_liked(&c.id));
                                        if is_cur {
                                            this.toggle_play();
                                        } else {
                                            let query = liked_album(&play_key, &this.favorites_view.filter);
                                            this.start_query_queue(query, None, false, play_name.clone());
                                        }
                                        this.invalidate(crate::region_views::Dirty::Queue, cx);
                                    }))
                            }),
                    )
                    .child(div().mt(p.px(9.0)).text_size(p.text(13.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(g.name.clone()))
                    .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).truncate().child(lead.map(|l| l.artist.clone()).unwrap_or_default()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.favorites_view.filter_active = false;
                        this.selected_album = Some(key.clone());
                        this.nav = ActiveNav::Albums;
                        this.invalidate(crate::region_views::Dirty::Nav, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        div().w_full().h(row_h).flex().gap(p.px(gap)).children(cards).into_any_element()
    })
    .pb(p.px(36.0))
    .into_any_element()
}
