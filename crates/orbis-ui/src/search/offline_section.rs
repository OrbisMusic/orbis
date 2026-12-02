use super::cache::OfflineCache;
use crate::album_card::{AlbumCardData, render_album_card};
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::rating::{render_rating, track_key};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::tracks::hover_actions::{bind_row_hover, render_row_hover_actions};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgba,
};
use orbis_types::{Track, format_clock};

pub fn render_offline_section(app: &OrbisApp, matches: &OfflineCache, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let total = matches.track_ids.len() + matches.albums.len();
    let total_s = total.to_string();

    let section_hdr = div().mb(p.px(12.0)).flex().items_center().justify_between().child(
        div()
            .flex()
            .items_center()
            .gap(p.px(8.0))
            .child(icon_svg("folder", 14.0 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "search.section_offline").to_uppercase()))
            .child(
                div()
                    .px(p.px(7.0))
                    .py(p.px(1.5))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .text_size(p.text(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent)
                    .child(total_s),
            ),
    );

    if total == 0 {
        return div()
            .w_full()
            .mb(p.px(24.0))
            .flex()
            .flex_col()
            .child(section_hdr)
            .child(
                div()
                    .w_full()
                    .px(p.px(16.0))
                    .py(p.px(18.0))
                    .rounded(p.r(12.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .text_size(p.text(13.0))
                    .text_color(p.muted)
                    .child(t(loc, "search.offline_empty")),
            )
            .into_any_element();
    }

    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();

    let mut block = div().w_full().mb(p.px(26.0)).flex().flex_col().child(section_hdr);

    if !matches.artists.is_empty() {
        let artist_chips: Vec<AnyElement> = matches
            .artists
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let n_click = name.clone();
                div()
                    .id(SharedString::from(format!("srch-art-{i}")))
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                    .child(icon_svg("users", 12.5 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_artist_detail(&n_click);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        block = block.child(div().mb(p.px(14.0)).flex().flex_wrap().gap(p.px(7.0)).children(artist_chips));
    }

    if !matches.albums.is_empty() {
        let cols = app.layout.album_cols().clamp(2, 5);
        let gap = if app.layout.content_w < 640.0 { 12.0 } else { 16.0 };
        let card_h = app.layout.album_card_h(cols, gap);
        let shown: Vec<&AlbumCardData> = matches.albums.iter().take(cols).collect();
        let mut cards: Vec<AnyElement> = shown
            .iter()
            .enumerate()
            .map(|(i, alb)| render_album_card((99, i), card_h, alb, (cur_id, is_live), app.rating(&crate::rating::album_key(&alb.key)), p, cx))
            .collect();
        cards.resize_with(cols, || div().flex_1().min_w(p.px(0.0)).into_any_element());
        block = block.child(div().w_full().mb(p.px(16.0)).flex().gap(p.px(gap)).children(cards));
    }

    if !matches.track_ids.is_empty() {
        let liked = app.liked_set();
        let all_ids = &matches.track_ids;
        let visible_tracks: Vec<&Track> = all_ids.iter().take(10).filter_map(|id| app.track_by_id(id)).collect();
        let track_rows: Vec<AnyElement> = visible_tracks
            .iter()
            .enumerate()
            .map(|(i, tr)| {
                let row_key = format!("srch-off-{}", tr.id);
                let hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
                let is_cur = tr.id == cur_id;
                let playing = is_cur && is_live;
                let is_liked = liked.contains(tr.id.as_str());
                let (tid_play, tid_click, tid_like) = (tr.id.clone(), tr.id.clone(), tr.id.clone());
                let queue_ids = all_ids.clone();
                let q_copy = all_ids.clone();

                div()
                    .id(SharedString::from(row_key.clone()))
                    .relative()
                    .w_full()
                    .px(p.px(12.0))
                    .py(p.px(8.0))
                    .bg(if is_cur {
                        Rgba { a: 0.13, ..p.accent }
                    } else if hovered {
                        Rgba { a: 0.08, ..p.accent }
                    } else {
                        rgba(0x00000000)
                    })
                    .border_b(p.bw())
                    .border_color(p.row_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .on_hover(bind_row_hover(row_key.clone(), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let pos = q_copy.iter().position(|x| x == &tid_click).unwrap_or(0);
                        this.start_queue(q_copy.to_vec(), pos, t(this.session.locale, "search.title"), None);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .items_center()
                            .gap(p.px(11.0))
                            .child(
                                div()
                                    .relative()
                                    .size(p.px(40.0))
                                    .rounded(p.r(7.0))
                                    .overflow_hidden()
                                    .bg(p.card)
                                    .flex_shrink_0()
                                    .child(render_track_cover(tr, p.r(7.0))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(p.px(0.0))
                                    .flex()
                                    .flex_col()
                                    .gap(p.px(1.5))
                                    .child(
                                        div()
                                            .text_size(p.text(13.6))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if is_cur { p.accent } else { p.ink })
                                            .truncate()
                                            .child(tr.title.clone()),
                                    )
                                    .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(p.px(10.0))
                            .when(app.layout.content_w >= 640.0, |el| el.child(render_rating(app, track_key(&tr.id), 11.0, p, cx)))
                            .child(
                                div()
                                    .px(p.px(7.0))
                                    .py(p.px(2.0))
                                    .rounded(p.r(6.0))
                                    .bg(p.badge_bg)
                                    .text_size(p.text(10.2))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child(tr.format.clone()),
                            )
                            .child(div().w(p.px(42.0)).text_size(p.text(11.8)).text_color(p.muted).child(format_clock(tr.duration)))
                            .child(
                                div()
                                    .id(SharedString::from(format!("srch-like-{i}")))
                                    .icon_tip(t(loc, if is_liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                                    .size(p.px(26.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg(if is_liked { "heart-fill" } else { "heart" }, 13.5 * p.m.zoom, if is_liked { p.accent } else { p.muted }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_like(&tid_like);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(hovered, |el| {
                        el.child(render_row_hover_actions(
                            &row_key,
                            &tr.id,
                            playing,
                            46.0,
                            move |a| {
                                let pos = queue_ids.iter().position(|x| x == &tid_play).unwrap_or(0);
                                a.start_queue(queue_ids.to_vec(), pos, t(a.session.locale, "search.title"), None);
                            },
                            app,
                            p,
                            cx,
                        ))
                    })
                    .into_any_element()
            })
            .collect();

        block = block.child(div().w_full().flex().flex_col().children(track_rows));
        if matches.track_ids.len() > 10 {
            let more_n = (matches.track_ids.len() - 10).to_string();
            block =
                block.child(div().mt(p.px(8.0)).text_size(p.text(11.8)).text_color(p.muted).child(tf(loc, "search.offline_more_tracks", &[("n", &more_n)])));
        }
    }

    block.into_any_element()
}
