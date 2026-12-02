//! The Home stats tiles: the whole visible library from `HomeFacts`, favourites from the session.

use super::section;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, Styled, div, linear_color_stop, linear_gradient, point,
    prelude::*, px,
};
use orbis_types::home_view::HomeFacts;

pub(super) fn render_stats(app: &OrbisApp, f: &HomeFacts, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    let hires_pct = if f.tracks == 0 { 0 } else { f.hires * 100 / f.tracks };
    // Each tile gets its own hue so the row reads as a set, not six copies.
    let tiles: [(&str, String, &'static str, Rgba); 6] = [
        ("music-2", f.tracks.to_string(), "home.stat_tracks", p.accent),
        ("disc-3", f.albums.to_string(), "home.stat_albums", gpui::rgb(0x7c5cff)),
        ("users", f.artists.to_string(), "home.stat_artists", gpui::rgb(0x14b8a6)),
        ("clock-check", format!("{:.1}h", f.seconds / 3600.0), "home.stat_hours", gpui::rgb(0xf59e0b)),
        ("audio-lines", format!("{hires_pct}%"), "home.stat_hires", gpui::rgb(0x22c55e)),
        ("heart-fill", app.session.liked.len().to_string(), "home.stat_favorites", gpui::rgb(0xf43f5e)),
    ];
    let cards = tiles.into_iter().map(|(icon, value, label, hue)| {
        let glow = |a: f32| Rgba { a, ..hue };
        div()
            .relative()
            .overflow_hidden()
            .flex_1()
            .min_w(px(140.0))
            .px(px(16.0))
            .pt(px(16.0))
            .pb(px(18.0))
            .rounded(px(18.0))
            .bg(linear_gradient(160.0, linear_color_stop(glow(0.20), 0.0), linear_color_stop(glow(0.04), 1.0)))
            .border_1()
            .border_color(glow(0.22))
            .shadow(vec![BoxShadow { color: glow(0.18).into(), offset: point(px(0.0), px(10.0)), blur_radius: px(24.0), spread_radius: px(-8.0) }])
            .hover(|st| st.border_color(glow(0.6)).bg(linear_gradient(160.0, linear_color_stop(glow(0.30), 0.0), linear_color_stop(glow(0.08), 1.0))))
            .flex()
            .flex_col()
            .gap(px(14.0))
            // Oversized faded watermark icon bleeding off the corner.
            .child(div().absolute().right(px(-14.0)).bottom(px(-18.0)).opacity(0.10).child(icon_svg(icon, 84.0, hue)))
            .child(
                div()
                    .size(px(36.0))
                    .rounded(px(12.0))
                    .bg(linear_gradient(135.0, linear_color_stop(hue, 0.0), linear_color_stop(glow(0.70), 1.0)))
                    .shadow(vec![BoxShadow { color: glow(0.45).into(), offset: point(px(0.0), px(4.0)), blur_radius: px(12.0), spread_radius: px(-2.0) }])
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_svg(icon, 17.0, gpui::rgb(0xffffff))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_size(px(30.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(value))
                    .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(p.muted).child(t(loc, label))),
            )
            .into_any_element()
    });
    section(t(loc, "home.stats_title"), None, p, div().w_full().flex().flex_wrap().gap(px(14.0)).pb(px(12.0)).children(cards))
}
