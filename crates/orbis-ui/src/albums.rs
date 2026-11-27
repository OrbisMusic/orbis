use crate::album_card::{AlbumCardData, FilterControlSpec, render_album_card, render_filter_control};
use crate::album_detail::render_album_detail;
use crate::album_logic::filter_and_sort_grouped;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::group_albums;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, prelude::*, px, rgba, uniform_list,
};
use std::sync::Arc;

pub fn render_albums_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let all_albums = group_albums(&app.tracks);
    if let Some(selected_key) = app.selected_album.as_deref()
        && let Some(grp) = all_albums.iter().find(|g| g.key == selected_key)
    {
        return render_album_detail(app, grp, p, cx);
    }

    let loc = app.session.locale;
    let total_n = all_albums.len();
    let albums = filter_and_sort_grouped(all_albums, &app.session.liked, app.album_fav_only, &app.album_filter, app.album_sort);
    let visible_ids: Vec<String> = albums.iter().flat_map(|g| g.tracks.iter().map(|t| t.id.clone())).collect();
    let visible_ids_shuf = visible_ids.clone();
    let count_arg = if albums.len() == total_n { total_n.to_string() } else { format!("{} / {}", albums.len(), total_n) };
    let count_text = tf(loc, "shelf.albums_count", &[("n", &count_arg)]);

    let play_pill = div()
        .mt(px(14.0)).h(px(38.0)).rounded(px(999.0)).bg(p.primary_btn).overflow_hidden()
        .flex().items_center().opacity(if visible_ids.is_empty() { 0.45 } else { 1.0 })
        .child(
            div()
                .id("albums-play-all")
                .h_full().pl(px(18.0)).pr(px(14.0)).flex().items_center().gap(px(8.0)).cursor_pointer()
                .hover(|s| s.opacity(0.88))
                .child(icon_svg("play-fill", 13.5, p.primary_ink))
                .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary_ink).child(t(loc, "hero.play")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !visible_ids.is_empty() {
                        this.start_queue(visible_ids.clone(), 0, t(this.session.locale, "albums.title"), None);
                        cx.notify();
                    }
                })),
        )
        .child(div().w(px(1.0)).h(px(18.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
        .child(
            div()
                .id("albums-shuffle-all")
                .h_full().pl(px(11.0)).pr(px(14.0)).flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(icon_svg("shuffle", 13.5, p.primary_ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !visible_ids_shuf.is_empty() {
                        this.start_shuffled_queue(visible_ids_shuf.clone(), t(this.session.locale, "albums.title"), None);
                        cx.notify();
                    }
                })),
        );

    let toolbar = div()
        .w_full().mb(px(16.0)).pb(px(12.0)).border_b_1().border_color(p.row_border)
        .flex().flex_wrap().items_center().justify_between().gap(px(10.0))
        .child(
            div().flex().items_center().gap(px(10.0))
                .child(
                    div()
                        .id("albums-focus-btn")
                        .h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(5.0))
                        .cursor_pointer().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(icon_svg("chevron-right", 13.5, p.muted))
                        .child(t(loc, "albums.focus"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_filter_active = false;
                            this.refresh_lens();
                            this.modal = Some(ModalKind::FacetLens);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("albums-fav-toggle")
                        .size(px(30.0)).rounded(px(999.0)).border_1()
                        .bg(if app.album_fav_only { p.active_glass } else { rgba(0x00000000) })
                        .border_color(if app.album_fav_only { p.accent } else { p.edge })
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg(if app.album_fav_only { "heart-fill" } else { "heart" }, 13.5, if app.album_fav_only { p.accent } else { p.subtle }))
                        .on_click(cx.listener(|this, _, _, cx| { this.album_fav_only = !this.album_fav_only; cx.notify(); })),
                ),
        )
        .child(
            div().flex().items_center().gap(px(8.0))
                .child(
                    div()
                        .id("albums-sort-btn")
                        .h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(5.0))
                        .cursor_pointer().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(t(loc, app.album_sort.label_key()))
                        .child(icon_svg("chevron-down", 13.5, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| { this.album_sort = this.album_sort.next(); cx.notify(); })),
                )
                .child(render_filter_control(
                    app,
                    FilterControlSpec {
                        id_prefix: "albums",
                        placeholder_key: "albums.filter_placeholder",
                        active: app.album_filter_active,
                        query: &app.album_filter,
                        on_activate: |this| this.album_filter_active = true,
                        on_clear: |this| {
                            this.album_filter.clear();
                            this.album_filter_active = false;
                        },
                    },
                    p,
                    cx,
                )),
        );

    let grid_body: AnyElement = if albums.is_empty() {
        div()
            .w_full().py(px(54.0)).rounded(px(14.0)).bg(p.card).border_1().border_color(p.edge)
            .flex().flex_col().items_center().gap(px(10.0))
            .child(icon_svg("disc-3", 30.0, p.muted))
            .child(div().text_size(px(14.2)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(t(loc, "albums.empty")))
            .when(app.album_fav_only || !app.album_filter.is_empty(), |el| {
                el.child(
                    div()
                        .id("albums-reset-filters")
                        .mt(px(4.0)).h(px(32.0)).px(px(14.0)).rounded(px(999.0))
                        .bg(p.active_glass).border_1().border_color(p.badge_border)
                        .flex().items_center().cursor_pointer().hover(|s| s.border_color(p.accent))
                        .text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                        .child(t(loc, "albums.clear_filters"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_fav_only = false;
                            this.album_filter.clear();
                            this.album_filter_active = false;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    } else {
        let cols = app.layout.album_cols().max(1);
        let gap = if app.layout.content_w < 640.0 { 12.0 } else { 18.0 };
        let card_h = app.layout.album_card_h(cols, gap);
        let cards: Arc<Vec<AlbumCardData>> = Arc::new(
            albums
                .into_iter()
                .map(|g| AlbumCardData {
                    key: g.key,
                    lead_id: g.lead.id.clone(),
                    album: g.lead.album.clone(),
                    artist: g.lead.artist.clone(),
                    cover_path: g.lead.cover_path.clone(),
                    track_ids: g.tracks.iter().map(|t| t.id.clone()).collect(),
                })
                .collect(),
        );
        let row_count = cards.len().div_ceil(cols);
        uniform_list(
            "albums-grid-scroll",
            row_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                let cur_id = this.current_track().map(|t| t.id.as_str()).unwrap_or("");
                let is_live = this.is_playing();
                let mut rows = Vec::with_capacity(range.len());
                for row_idx in range {
                    let start = row_idx * cols;
                    let end = (start + cols).min(cards.len());
                    let mut row_cards: Vec<AnyElement> = (start..end)
                        .enumerate()
                        .map(|(col_idx, i)| render_album_card((row_idx, col_idx), card_h, &cards[i], cur_id, is_live, p, cx))
                        .collect();
                    row_cards.resize_with(cols, || div().flex_1().min_w(px(0.0)).into_any_element());
                    rows.push(
                        div()
                            .w_full().pb(px(20.0)).flex().gap(px(gap))
                            .children(row_cards)
                            .into_any_element(),
                    );
                }
                rows
            }),
        )
        .flex_1().min_h(px(0.0)).w_full().pb(px(36.0))
        .into_any_element()
    };

    div()
        .id("albums-page")
        .flex_1().min_h(px(0.0)).w_full().overflow_hidden().flex().flex_col()
        .child(
            div().flex_shrink_0().mt(px(42.0)).pt(px(8.0)).mb(px(18.0)).flex().flex_col().items_start()
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "albums.title")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(div().mt(px(4.0)).text_size(px(12.8)).text_color(p.muted).child(count_text))
                .child(play_pill),
        )
        .child(div().flex_shrink_0().child(toolbar))
        .child(grid_body)
        .into_any_element()
}
