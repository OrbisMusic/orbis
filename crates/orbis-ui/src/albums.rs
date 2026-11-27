use crate::album_detail::render_album_detail;
use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::library_logic::{AlbumGroup, build_shuffled_queue, fresh_shuffle_seed, group_albums};
use crate::play_morph::play_pause_icon;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgba,
};
use orbis_types::Track;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlbumSort {
    #[default]
    ByArtist,
    ByTitle,
    ByTracks,
    ByFormat,
}

impl AlbumSort {
    pub fn next(self) -> Self {
        match self {
            Self::ByArtist => Self::ByTitle,
            Self::ByTitle => Self::ByTracks,
            Self::ByTracks => Self::ByFormat,
            Self::ByFormat => Self::ByArtist,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByArtist => "albums.sort_artist",
            Self::ByTitle => "albums.sort_title",
            Self::ByTracks => "albums.sort_tracks",
            Self::ByFormat => "albums.sort_format",
        }
    }
}

pub fn filter_and_sort_albums<'a>(
    tracks: &'a [Track],
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
) -> Vec<AlbumGroup<'a>> {
    let q = query.trim().to_lowercase();
    let mut albums: Vec<AlbumGroup<'a>> = group_albums(tracks)
        .into_iter()
        .map(|mut grp| {
            if grp.lead.cover_path.is_none()
                && let Some(&with_art) = grp.tracks.iter().find(|t| t.cover_path.is_some())
            {
                grp.lead = with_art;
            }
            grp
        })
        .filter(|grp| !fav_only || grp.tracks.iter().any(|t| liked.contains(&t.id)))
        .filter(|grp| {
            q.is_empty()
                || grp.lead.album.to_lowercase().contains(&q)
                || grp.lead.artist.to_lowercase().contains(&q)
                || grp.lead.genre.to_lowercase().contains(&q)
                || grp.lead.format.to_lowercase().contains(&q)
        })
        .collect();

    match sort {
        AlbumSort::ByArtist => albums.sort_by(|a, b| {
            a.lead.artist.to_lowercase().cmp(&b.lead.artist.to_lowercase())
                .then_with(|| a.lead.album.to_lowercase().cmp(&b.lead.album.to_lowercase()))
        }),
        AlbumSort::ByTitle => albums.sort_by(|a, b| {
            a.lead.album.to_lowercase().cmp(&b.lead.album.to_lowercase())
                .then_with(|| a.lead.artist.to_lowercase().cmp(&b.lead.artist.to_lowercase()))
        }),
        AlbumSort::ByTracks => albums.sort_by(|a, b| {
            b.tracks.len().cmp(&a.tracks.len())
                .then_with(|| a.lead.album.to_lowercase().cmp(&b.lead.album.to_lowercase()))
        }),
        AlbumSort::ByFormat => albums.sort_by(|a, b| {
            a.lead.is_lossy.cmp(&b.lead.is_lossy)
                .then_with(|| b.lead.sample_rate.cmp(&a.lead.sample_rate))
                .then_with(|| b.lead.bit_depth.cmp(&a.lead.bit_depth))
                .then_with(|| a.lead.album.to_lowercase().cmp(&b.lead.album.to_lowercase()))
        }),
    }
    albums
}

pub fn render_albums_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let all_albums = group_albums(&app.tracks);
    if let Some(selected_key) = app.selected_album.as_deref()
        && let Some(grp) = all_albums.iter().find(|g| g.key == selected_key)
    {
        return render_album_detail(app, grp, p, cx);
    }

    let loc = app.session.locale;
    let total_n = all_albums.len();
    let albums = filter_and_sort_albums(&app.tracks, &app.session.liked, app.album_fav_only, &app.album_filter, app.album_sort);
    let visible_ids: Vec<String> = albums.iter().flat_map(|g| g.tracks.iter().map(|t| t.id.clone())).collect();
    let visible_ids_shuf = visible_ids.clone();
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.audio.is_playing();
    let count_text = if albums.len() == total_n {
        let n = total_n.to_string();
        tf(loc, "shelf.albums_count", &[("n", &n)])
    } else {
        let s = format!("{} / {}", albums.len(), total_n);
        tf(loc, "shelf.albums_count", &[("n", &s)])
    };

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
                        let shuf = build_shuffled_queue(&visible_ids_shuf, 0, fresh_shuffle_seed());
                        this.start_queue(shuf, 0, t(this.session.locale, "albums.title"), None);
                        cx.notify();
                    }
                })),
        );

    let filter_ctrl: AnyElement = if app.album_filter_active || !app.album_filter.is_empty() {
        div()
            .id("albums-filter-box")
            .w(px(216.0)).h(px(30.0)).px(px(10.0)).rounded(px(999.0))
            .bg(p.card).border_1().border_color(if app.album_filter_active { p.accent } else { p.edge })
            .flex().items_center().gap(px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0, if app.album_filter_active { p.accent } else { p.muted }))
            .child(
                div()
                    .flex_1().min_w(px(0.0)).flex().items_center().overflow_hidden()
                    .child(
                        div()
                            .text_size(px(12.2))
                            .text_color(if app.album_filter.is_empty() { p.muted } else { p.ink })
                            .truncate()
                            .child(if app.album_filter.is_empty() { t(loc, "albums.filter_placeholder").into() } else { app.album_filter.clone() }),
                    )
                    .when(app.album_filter_active, |el| el.child(div().ml(px(1.0)).w(px(1.5)).h(px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div()
                    .id("albums-filter-clear")
                    .size(px(18.0)).rounded(px(999.0)).flex().items_center().justify_center().cursor_pointer()
                    .hover(|s| s.bg(p.active_glass))
                    .child(icon_svg("x", 11.5, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.album_filter.clear();
                        this.album_filter_active = false;
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.album_filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    } else {
        div()
            .id("albums-filter-btn")
            .h(px(30.0)).px(px(10.0)).rounded(px(8.0)).flex().items_center().gap(px(6.0))
            .cursor_pointer().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg("search", 13.5, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.album_filter_active = true;
                cx.notify();
            }))
            .into_any_element()
    };

    let toolbar = div()
        .w_full().mb(px(20.0)).pb(px(12.0)).border_b_1().border_color(p.row_border)
        .flex().items_center().justify_between().gap(px(12.0))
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
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_fav_only = !this.album_fav_only;
                            cx.notify();
                        })),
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
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_sort = this.album_sort.next();
                            cx.notify();
                        })),
                )
                .child(filter_ctrl),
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
        let mut rows: Vec<AnyElement> = Vec::new();
        for (row_idx, chunk) in albums.chunks(5).enumerate() {
            let mut cards: Vec<AnyElement> = Vec::with_capacity(5);
            for (col_idx, grp) in chunk.iter().enumerate() {
                let lead = grp.lead;
                let key = grp.key.clone();
                let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
                let album_name = lead.album.clone();
                let playing = is_live && grp.tracks.iter().any(|t| t.id == cur_id);
                cards.push(
                    div()
                        .id(SharedString::from(format!("alb-card-{row_idx}-{col_idx}")))
                        .flex_1().min_w(px(0.0)).flex().flex_col().cursor_pointer()
                        .child(
                            div()
                                .relative().w_full().h(px(176.0)).rounded(px(10.0)).overflow_hidden().bg(p.card)
                                .child(render_cover_fill(lead.cover_path.as_deref(), &lead.id, 60.0, 10.0))
                                .child(corner_mask(10.0, p.canvas))
                                .child(div().absolute().inset_0().rounded(px(10.0)).border_1().border_color(rgba(0xffffff18)).hover(|s| s.border_color(p.accent)))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("alb-play-{row_idx}-{col_idx}")))
                                        .absolute().right(px(10.0)).bottom(px(10.0)).size(px(34.0)).rounded(px(999.0))
                                        .bg(p.accent).flex().items_center().justify_center().hover(|s| s.opacity(0.9))
                                        .child(play_pause_icon(SharedString::from(format!("alb-morph-{row_idx}-{col_idx}")), playing, 15.5, p.primary_ink))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            let is_cur = this.current_track().is_some_and(|c| album_ids.iter().any(|id| id == &c.id));
                                            if is_cur { this.toggle_play(); } else { this.start_queue(album_ids.clone(), 0, album_name.clone(), None); }
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(div().mt(px(9.0)).text_size(px(13.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(lead.album.clone()))
                        .child(div().mt(px(2.0)).text_size(px(12.2)).text_color(p.muted).truncate().child(lead.artist.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.album_filter_active = false;
                            this.selected_album = Some(key.clone());
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
            for _ in chunk.len()..5 {
                cards.push(div().flex_1().min_w(px(0.0)).into_any_element());
            }
            rows.push(div().w_full().flex().gap(px(18.0)).children(cards).into_any_element());
        }
        div().w_full().flex().flex_col().gap(px(22.0)).children(rows).into_any_element()
    };

    div()
        .w_full().pb(px(36.0)).flex().flex_col()
        .child(
            div().mt(px(42.0)).pt(px(8.0)).mb(px(20.0)).flex().flex_col().items_start()
                .child(
                    div().flex().items_baseline()
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "albums.title")))
                        .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
                )
                .child(div().mt(px(4.0)).text_size(px(12.8)).text_color(p.muted).child(count_text))
                .child(play_pill),
        )
        .child(toolbar)
        .child(grid_body)
        .into_any_element()
}
