use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::Track;
use std::collections::HashSet;

pub fn render_favorites_collage(
    app: &OrbisApp,
    all_fav_tracks: &[&Track],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let mut seen_albums = HashSet::new();
    let tiles: Vec<&Track> = all_fav_tracks
        .iter()
        .copied()
        .filter(|tr| seen_albums.insert(tr.cluster_key()))
        .take(4)
        .collect();
    let lossless_n = all_fav_tracks.iter().filter(|t| !t.is_lossy).count();
    let hires_n = all_fav_tracks
        .iter()
        .filter(|t| t.is_dsd || t.bit_depth >= 24 || t.sample_rate > 48_000)
        .count();

    let mut seen_artists = HashSet::new();
    let artists: Vec<&str> = all_fav_tracks
        .iter()
        .map(|t| t.artist.as_str())
        .filter(|a| !a.is_empty() && seen_artists.insert(a.to_lowercase()))
        .take(4)
        .collect();
    let featuring = if artists.is_empty() {
        t(loc, "favs.vault_subtitle").to_string()
    } else {
        tf(loc, "favs.featuring", &[("artists", &artists.join(", "))])
    };

    let mosaic = super::mosaic::render_collage_mosaic(&tiles, p);

    let has_tracks = !all_fav_tracks.is_empty();
    let badge_pill = |label: String| {
        div()
            .px(p.px(8.0))
            .py(p.px(2.5))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .text_size(p.text(10.8))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.accent)
            .child(label)
    };
    let action_pill = |id: &'static str,
                       ico: &'static str,
                       label: &'static str,
                       on_press: fn(&mut OrbisApp),
                       cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .h(p.px(32.0))
            .px(p.px(12.0))
            .rounded(p.r(999.0))
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg(ico, 13.5 * z, p.accent))
            .child(
                div()
                    .text_size(p.text(12.2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(label),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                on_press(this);
                cx.notify();
            }))
    };

    div()
        .w_full()
        .mb(p.px(18.0))
        .p(p.px(16.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(220.0))
                .flex()
                .items_center()
                .gap(p.px(16.0))
                .child(mosaic)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .text_size(p.text(16.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .truncate()
                                .child(t(loc, "favs.vault_title")),
                        )
                        .child(
                            div()
                                .text_size(p.text(12.6))
                                .text_color(p.subtle)
                                .truncate()
                                .child(featuring),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(6.0))
                                .when(lossless_n > 0, |el| {
                                    el.child(badge_pill(format!("{lossless_n} Lossless")))
                                })
                                .when(hires_n > 0, |el| {
                                    el.child(badge_pill(format!("{hires_n} Hi-Res")))
                                }),
                        ),
                ),
        )
        .when(has_tracks, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(action_pill(
                        "favs-queue-all",
                        "list-music",
                        t(loc, "favs.queue_all"),
                        OrbisApp::queue_all_favorites,
                        cx,
                    ))
                    .child(action_pill(
                        "favs-save-playlist",
                        "plus",
                        t(loc, "favs.save_playlist"),
                        OrbisApp::save_favorites_as_playlist,
                        cx,
                    )),
            )
        })
        .into_any_element()
}
