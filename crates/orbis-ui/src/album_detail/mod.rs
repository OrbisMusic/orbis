mod actions;
mod editions;

use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::i18n::{t, tf};
use crate::library_logic::AlbumGroup;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use actions::render_action_row;
use editions::render_edition_pills;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::format_clock;

pub fn render_album_detail(
    app: &OrbisApp,
    grp: &AlbumGroup<'_>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (loc, lead, z) = (app.session.locale, grp.lead, p.m.zoom);
    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let album_ids: Vec<String> = grp.tracks.iter().map(|t| t.id.clone()).collect();
    let graph_section =
        crate::graph_credits_panel::render_album_graph_section(app, &album_ids, p, cx);
    let total_secs: f64 = grp.tracks.iter().map(|t| t.duration).sum();
    let tr_n = grp.tracks.len().to_string();
    let meta_line = format!(
        "{} · {} · {} · {}",
        lead.artist,
        lead.genre,
        tf(loc, "modal.tracks_count", &[("n", &tr_n)]),
        format_clock(total_secs)
    );
    let spec_pill = format!(
        "{} · {}-bit / {:.1} kHz",
        lead.format,
        lead.bit_depth,
        f64::from(lead.sample_rate) / 1000.0
    );
    let cluster_key = lead.cluster_key();
    let ai_meta_section =
        crate::metadata_panel::render_album_metadata_section(app, &cluster_key, p, cx);
    let edition_pills = render_edition_pills(app, &cluster_key, p, cx);

    let show_album_col = app.layout.show_track_row_album();
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 132.0 } else { 176.0 };
    let r10 = f32::from(p.r(10.0));
    let mut rows = Vec::with_capacity(grp.tracks.len());
    for (idx, tr) in grp.tracks.iter().enumerate() {
        rows.push(render_track_row(
            tr,
            &format!("alb-pg-tr-{idx}-{}", tr.id),
            None,
            is_live && tr.id == cur_id,
            show_album_col,
            p,
            cx,
        ));
    }

    let header_card = div()
        .relative()
        .w_full()
        .p(p.px(if stacked { 16.0 } else { 22.0 }))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(
            div()
                .relative()
                .size(p.px(cover_sz))
                .rounded(p.r(10.0))
                .overflow_hidden()
                .bg(p.canvas)
                .flex_shrink_0()
                .child(render_cover_fill(
                    lead.cover_path.as_deref(),
                    &lead.id,
                    66.0 * z,
                    r10,
                ))
                .child(corner_mask(r10, p.card))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(p.r(10.0))
                        .border(p.bw())
                        .border_color(rgba(0xffffff18)),
                ),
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
                        .when(!stacked, |el| el.pr(p.px(128.0)))
                        .child(
                            div()
                                .text_size(p.text(10.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(t(loc, "modal.album_edition")),
                        )
                        .child(
                            div()
                                .px(p.px(8.0))
                                .py(p.px(2.5))
                                .rounded(p.r(999.0))
                                .bg(p.badge_bg)
                                .border(p.bw())
                                .border_color(p.badge_border)
                                .text_size(p.text(10.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(spec_pill),
                        )
                        .children(edition_pills),
                )
                .child(
                    div()
                        .text_size(p.text(if stacked { 22.0 } else { 28.0 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(lead.album.clone()),
                )
                .child(
                    div()
                        .text_size(p.text(13.2))
                        .text_color(p.subtle)
                        .truncate()
                        .child(meta_line),
                )
                .child(render_action_row(app, grp, album_ids, p, cx)),
        )
        .child(
            div()
                .id("alb-back-btn")
                .absolute()
                .top(p.px(if stacked { 16.0 } else { 18.0 }))
                .right(p.px(if stacked { 16.0 } else { 20.0 }))
                .h(p.px(30.0))
                .pl(p.px(9.0))
                .pr(p.px(12.0))
                .rounded(p.r(999.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                .child(icon_svg("chevron-left", 14.0 * z, p.subtle))
                .child(
                    div()
                        .text_size(p.text(12.2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "albums.title")),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.selected_album = None;
                    cx.notify();
                })),
        );

    div()
        .w_full()
        .pb(p.px(36.0))
        .flex()
        .flex_col()
        .gap(p.px(22.0))
        .child(div().mt(p.px(48.0)).pt(p.px(6.0)).child(header_card))
        .when_some(ai_meta_section, |el, sec| el.child(sec))
        .when_some(graph_section, |el, sec| el.child(sec))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(
                    div()
                        .text_size(p.text(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(loc, "nav.tracks")),
                )
                .child(div().border_t(p.bw()).border_color(p.edge).children(rows)),
        )
        .into_any_element()
}
