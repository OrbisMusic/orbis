use super::state::format_playlist_duration;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px,
};
use orbis_types::{Playlist, Track};
use std::collections::HashSet;

mod actions;
mod menu;
mod mosaic;
mod title;

use actions::render_hero_actions;
use mosaic::render_playlist_mosaic;
use title::render_hero_title;

pub fn render_playlist_hero(
    app: &OrbisApp,
    pl: &Playlist,
    songs: &[&Track],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 128.0 } else { 172.0 };
    let can_play = !songs.is_empty();

    let lossless_n = songs.iter().filter(|t| !t.is_lossy).count();
    let hires_n = songs
        .iter()
        .filter(|t| t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000)
        .count();
    let tr_n = songs.len().to_string();
    let dur = format_playlist_duration(songs);

    let mut seen_artists = HashSet::new();
    let artists: Vec<&str> = songs
        .iter()
        .map(|tr| tr.artist.as_str())
        .filter(|a| !a.is_empty() && seen_artists.insert(a.to_lowercase()))
        .take(3)
        .collect();
    let meta_line = if songs.is_empty() {
        tf(loc, "modal.tracks_count", &[("n", &tr_n)])
    } else if artists.is_empty() {
        format!("{} · {dur}", tf(loc, "modal.tracks_count", &[("n", &tr_n)]))
    } else {
        format!(
            "{} · {dur} · {}",
            tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
            artists.join(", ")
        )
    };

    let artwork = render_playlist_mosaic(pl, songs, cover_sz, p);
    let title_block = render_hero_title(app, pl, stacked, p, cx);

    let badge_pill = |txt: String| {
        div()
            .px(p.px(8.0))
            .py(p.px(2.5))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .text_size(p.text(10.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.accent)
            .child(txt)
    };

    div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(18.0))
        .w_full()
        .p(p.px(if stacked { 16.0 } else { 22.0 }))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(artwork)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(9.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(7.0))
                        .child(
                            div()
                                .text_size(p.text(10.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(t(loc, "playlist.badge")),
                        )
                        .when(lossless_n > 0, |el| {
                            el.child(badge_pill(format!("{lossless_n} Lossless")))
                        })
                        .when(hires_n > 0, |el| {
                            el.child(badge_pill(format!("{hires_n} Hi-Res")))
                        }),
                )
                .child(title_block)
                .child(
                    div()
                        .text_size(p.text(13.0))
                        .text_color(p.subtle)
                        .truncate()
                        .child(meta_line),
                )
                .child(render_hero_actions(app, pl, can_play, p, cx)),
        )
        .into_any_element()
}
