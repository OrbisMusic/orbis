use crate::assets::icon_svg;
use crate::cover::{hero_height, render_hero_backdrop, render_track_cover};
use crate::i18n::{t, tf};
use crate::library_logic::AlbumGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient,
    point, prelude::*, rgb, rgba,
};
use orbis_types::format_clock;

pub(super) fn render_album_hero(
    app: &OrbisApp,
    grp: &AlbumGroup<'_>,
    cluster_key: &str,
    edition_pills: Vec<AnyElement>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let loc = app.session.locale;
    let lead = grp.lead;
    let ai_curate_prompt = format!(
        "Curate a seamless acoustic continuation from album '{}' by {} (seed track_id='{}', genre='{}'). Use start_orbit_radio with enqueue_next so playback is not interrupted.",
        lead.album, lead.artist, lead.id, lead.genre
    );
    let total_secs: f64 = grp.tracks.iter().map(|t| t.duration).sum();
    let tr_n = grp.tracks.len().to_string();
    let artist_link_name = lead.artist.clone();
    let meta_rest = format!("· {} · {} · {}", lead.genre, tf(loc, "modal.tracks_count", &[("n", &tr_n)]), format_clock(total_secs));
    let show_spec_pill = edition_pills.is_empty();
    let spec_pill = format!("{} · {}-bit / {:.1} kHz", lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0);
    let cluster_key_ai = cluster_key.to_string();
    let cluster_key_all = cluster_key.to_string();
    let ai_meta_busy = app.engine_ui.meta.busy_albums.contains(cluster_key);
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 148.0 } else { 220.0 };
    let white = rgb(0xffffff);
    let backdrop = app
        .engine_ui
        .meta
        .artist_meta
        .get(&orbis_types::catalog_keys::artist_key(&lead.artist))
        .and_then(|m| m.image_path.as_deref())
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file() && lead.cover_path.as_ref() != Some(p))
        .or_else(|| grp.tracks.iter().filter_map(|t| t.cover_path.as_ref()).find(|p| lead.cover_path.as_ref() != Some(*p)).cloned());

    // Translucent pill that reads on the dark hero in both themes.
    let glass_pill = |id: &'static str| {
        div()
            .id(id)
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
    };
    let hero_ai_pill = |id: &'static str, icon: &'static str, label: String| {
        glass_pill(id)
            .when(stacked, |el| el.icon_tip(label.clone(), p))
            .child(icon_svg(icon, 13.5 * p.m.zoom, white))
            .when(!stacked, |el| el.child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(white).child(label)))
    };

    div()
        .group("alb-hero")
        // min_h, not h: a two-line title in the stacked layout may need a little more.
        .relative()
        .w_full()
        .min_h(p.px(hero_height(stacked)))
        .flex()
        .flex_col()
        .justify_end()
        .rounded(p.r(18.0))
        .overflow_hidden()
        .bg(rgb(0x17151f))
        .child(render_hero_backdrop(backdrop.as_deref(), &crate::cover::track_cover_seed(lead), p.r(18.0)))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).bg(linear_gradient(
            180.0,
            linear_color_stop(rgba(0x0b0a1459), 0.0),
            linear_color_stop(rgba(0x0b0a14f0), 1.0),
        )))
        .child(div().absolute().inset_0().rounded(p.r(18.0)).border(p.bw()).border_color(rgba(0xffffff1a)))
        .child(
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
                        .rounded(p.r(8.0))
                        .overflow_hidden()
                        .flex_shrink_0()
                        .shadow(vec![BoxShadow {
                            color: rgba(0x00000099).into(),
                            offset: point(p.px(0.0), p.px(18.0)),
                            blur_radius: p.px(48.0),
                            spread_radius: p.px(-6.0),
                        }])
                        .child(render_track_cover(lead, p.r(8.0))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(p.px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(8.0))
                                .child(div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(white).child(t(loc, "modal.album_edition")))
                                .when(show_spec_pill, |el| {
                                    el.child(
                                        div()
                                            .px(p.px(8.0))
                                            .py(p.px(2.5))
                                            .rounded(p.r(999.0))
                                            .bg(rgba(0xffffff1f))
                                            .text_size(p.text(10.4))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(white)
                                            .child(spec_pill),
                                    )
                                })
                                .children(edition_pills),
                        )
                        .child(
                            div()
                                .text_size(p.text(if stacked { 32.0 } else { 64.0 }))
                                .line_height(p.px(if stacked { 38.0 } else { 70.0 }))
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(white)
                                .line_clamp(2)
                                .child(lead.album.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(p.px(6.0))
                                .text_size(p.text(13.6))
                                .text_color(rgba(0xffffffb3))
                                .child(
                                    div()
                                        .id("alb-detail-artist-link")
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(white)
                                        .cursor_pointer()
                                        .hover(|s| s.underline())
                                        .child(lead.artist.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.open_artist_detail(&artist_link_name, cx);
                                            this.invalidate(crate::region_views::Dirty::Nav, cx);
                                        })),
                                )
                                .child(div().truncate().child(meta_rest)),
                        ),
                ),
        )
        .when(app.is_ai_configured() || ai_meta_busy, |el| {
            let ai_ready = app.is_ai_configured();
            el.child(
                div()
                    .absolute()
                    .top(p.px(16.0))
                    .left(p.px(if stacked { 16.0 } else { 20.0 }))
                    .right(p.px(if stacked { 16.0 } else { 20.0 }))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(p.px(8.0))
                    .when(!ai_meta_busy, |el| el.opacity(0.0).group_hover("alb-hero", |s| s.opacity(1.0)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(p.px(8.0))
                            .when(ai_ready && !ai_meta_busy, |el| {
                                el.child(hero_ai_pill("alb-detail-ai-curate", "sparkles", t(loc, "album.ai_curate").into()).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.ask_ai_with_prompt(ai_curate_prompt.clone(), true, cx);
                                        this.invalidate_each(
                                            [crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Toast],
                                            cx,
                                        );
                                    },
                                )))
                            })
                            .child(
                                hero_ai_pill(
                                    "alb-detail-ai-meta",
                                    if ai_meta_busy { "stop-fill" } else { "sparkles" },
                                    t(loc, if ai_meta_busy { "radio.stop" } else { "album.ai_metadata" }).into(),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.engine_ui.meta.busy_albums.contains(&cluster_key_ai) {
                                        this.stop_album_metadata_ai(&cluster_key_ai, cx);
                                    } else {
                                        this.generate_album_metadata_ai(cluster_key_ai.clone(), cx);
                                        this.invalidate_each(crate::region_views::Dirty::meta(), cx);
                                    }
                                })),
                            )
                            .when(ai_ready && !ai_meta_busy, |el| {
                                el.child(hero_ai_pill("alb-detail-ai-all-tracks", "sparkles", t(loc, "album.ai_all_tracks").into()).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.generate_album_tracks_ai(cluster_key_all.clone(), cx);
                                        this.invalidate_each(crate::region_views::Dirty::meta(), cx);
                                    },
                                )))
                            }),
                    ),
            )
        })
}
