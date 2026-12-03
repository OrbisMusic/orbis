use super::super::card::render_artist_avatar;
use super::super::profile::active_span;
use super::super::state::artist_monogram;
use crate::assets::icon_svg;
use crate::cover::{hero_height, render_hero_backdrop};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    BoxShadow, Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, point,
    prelude::*, rgb, rgba,
};
use orbis_types::artist_view::ArtistDetail;
use orbis_types::{ArtistMetadata, format_clock};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_artist_hero(
    app: &OrbisApp,
    key: &str,
    grp: &ArtistDetail,
    meta: Option<&ArtistMetadata>,
    busy: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let loc = app.session.locale;
    let alb_n = grp.album_count.to_string();
    let tr_n = grp.track_count.to_string();
    let mut meta_bits = vec![tf(loc, "shelf.albums_count", &[("n", &alb_n)]), tf(loc, "modal.tracks_count", &[("n", &tr_n)]), format_clock(grp.total_secs)];
    if let Some(span) = meta.and_then(|m| active_span(m, loc)) {
        meta_bits.insert(0, span);
    }
    let meta_line = meta_bits.join("  ·  ");

    // Keep the foreground avatar and background cover distinct: portrait vs album cover, or another album / pattern.
    let portrait = meta.and_then(|m| m.image_path.as_deref()).map(std::path::PathBuf::from).filter(|p| p.is_file());
    let has_portrait = portrait.is_some();
    let avatar = portrait.or_else(|| grp.lead.cover_path.clone());
    let backdrop = grp
        .lead
        .cover_path
        .as_ref()
        .filter(|p| avatar.as_ref() != Some(*p))
        .cloned()
        .or_else(|| grp.albums.iter().filter_map(|a| a.lead.cover_path.as_ref()).find(|p| avatar.as_ref() != Some(*p)).cloned());
    // The tracks' artist already carries any allowed catalog rename (placeholders only), so the page
    // agrees with the user's tags instead of showing a catalog name the tracks don't use.
    let display_name = grp.name.clone();
    let tagline = meta.map(|m| m.tagline.trim().to_string()).filter(|s| !s.is_empty());
    let kind_line = [
        Some(t(loc, "artists.badge").to_string()),
        meta.and_then(|m| m.artist_type.clone()).map(|s| s.to_uppercase()),
        meta.and_then(|m| m.country.clone()).map(|s| s.to_uppercase()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("  ·  ");
    let genres: Vec<String> = meta
        .map(|m| if m.online_genres.is_empty() { m.genres.clone() } else { m.online_genres.clone() })
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| grp.genres.clone());
    let photo_credit = if has_portrait { meta.and_then(|m| m.image_credit.clone()) } else { None };

    let gen_key = key.to_string();
    let (gen_name, gen_genres) = (grp.name.clone(), grp.genres.clone());
    let stacked = app.layout.album_detail_stacked();
    let hero_h = hero_height(stacked);
    let cover_sz = if stacked { 148.0 } else { 220.0 };
    let white = rgb(0xffffff);
    let verified = meta.is_some_and(|m| m.musicbrainz_id.is_some());
    let profile_lbl = t(
        loc,
        if busy {
            "artists.profile_busy"
        } else if meta.is_some() {
            "artists.profile_refresh"
        } else {
            "artists.profile_build"
        },
    );

    div()
        .relative()
        .w_full()
        .min_h(p.px(hero_h))
        .flex()
        .flex_col()
        .justify_end()
        .rounded(p.r(18.0))
        .overflow_hidden()
        .bg(rgb(0x17151f))
        .child(render_hero_backdrop(backdrop.as_deref(), key, p.r(18.0)))
        // Bottom-heavy scrim so the name reads over any photo.
        .child(div().absolute().inset_0().rounded(p.r(18.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x0b0a1414), 0.0),
            linear_color_stop(rgba(0x0b0a14eb), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).border(p.bw()).border_color(rgba(0xffffff1a)))
        .child(
            // In normal flow (not absolute): gpui gives absolutely placed text no width, so it ellipsizes to "…".
            div()
                .relative()
                .w_full()
                .px(p.px(if stacked { 20.0 } else { 32.0 }))
                .pt(p.px(64.0))
                .pb(p.px(if stacked { 32.0 } else { 40.0 }))
                .flex()
                .when(stacked, |el| el.flex_col().items_start().gap(p.px(18.0)))
                .when(!stacked, |el| el.items_end().gap(p.px(30.0)))
                .child(
                    div()
                        .relative()
                        .size(p.px(cover_sz))
                        .rounded(p.r(cover_sz * 0.5))
                        .flex_shrink_0()
                        .shadow(vec![BoxShadow {
                            color: rgba(0x00000099).into(),
                            offset: point(p.px(0.0), p.px(18.0)),
                            blur_radius: p.px(48.0),
                            spread_radius: p.px(-6.0),
                        }])
                        .child(render_artist_avatar(&artist_monogram(&grp.name), &grp.lead.id, avatar.as_deref(), cover_sz, p)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(7.0))
                                .when(verified, |el| {
                                    el.child(
                                        div().size(p.px(18.0)).rounded(p.r(999.0)).bg(rgb(0x3d91ff)).flex().items_center().justify_center().child(icon_svg(
                                            "check",
                                            11.0 * p.m.zoom,
                                            white,
                                        )),
                                    )
                                })
                                .child(div().text_size(p.text(11.5)).font_weight(FontWeight::BOLD).text_color(white).child(kind_line)),
                        )
                        .child(
                            div()
                                .w_full()
                                .text_size(p.text(if stacked { 32.0 } else { 64.0 }))
                                .line_height(p.px(if stacked { 38.0 } else { 70.0 }))
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(white)
                                .line_clamp(2)
                                .child(display_name),
                        )
                        .when_some(tagline, |el, tl| {
                            el.child(div().w_full().max_w(p.px(720.0)).text_size(p.text(14.0)).text_color(rgba(0xffffffd9)).line_clamp(1).child(tl))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(10.0))
                                .child(div().text_size(p.text(12.8)).text_color(rgba(0xffffffb3)).child(meta_line))
                                .children(genres.iter().take(3).map(|g| {
                                    div()
                                        .px(p.px(9.0))
                                        .py(p.px(2.5))
                                        .rounded(p.r(999.0))
                                        .bg(rgba(0xffffff1f))
                                        .text_size(p.text(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(white)
                                        .child(g.clone())
                                })),
                        ),
                ),
        )
        .when_some(photo_credit, |el, credit| {
            el.child(div().absolute().bottom(p.px(10.0)).right(p.px(14.0)).text_size(p.text(10.0)).text_color(rgba(0xffffff8c)).child(tf(
                loc,
                "artists.photo_credit",
                &[("credit", &credit)],
            )))
        })
        .when(app.is_ai_configured() || busy, |el| {
            el.child(
                div()
                    .id("art-detail-ai-bio")
                    .absolute()
                    .top(p.px(16.0))
                    .right(p.px(if stacked { 16.0 } else { 20.0 }))
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .bg(rgba(0x0b0a1466))
                    .border(p.bw())
                    .border_color(rgba(0xffffff33))
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgba(0x0b0a14a6)))
                    .child(icon_svg(if busy { "stop-fill" } else { "sparkles" }, 13.5 * p.m.zoom, white))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(white).child(if busy {
                        t(loc, "radio.stop")
                    } else {
                        profile_lbl
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.engine_ui.meta.busy_artists.contains(&gen_key) {
                            this.stop_artist_metadata_ai(&gen_key, cx);
                        } else {
                            // Built on click, not per frame: it copies every album and title of the artist.
                            this.request_artist_metadata_ai(gen_key.clone(), gen_name.clone(), gen_genres.clone(), cx);
                            this.invalidate_each(crate::region_views::Dirty::meta(), cx);
                        }
                    })),
            )
        })
}
