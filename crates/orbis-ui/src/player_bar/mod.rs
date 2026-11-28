mod right;
mod transport;

use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::tier_badge;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use right::render_right_cluster;
use transport::{render_seek_row, render_transport};

pub fn render_player_bar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let layout = app.layout;
    let compact = layout.player_compact();
    let hide_badge_text = layout.player_hide_badge_text();
    let Some(cur) = app.current_track().cloned() else {
        return div()
            .h(p.px(layout.player_h))
            .bg(p.player)
            .into_any_element();
    };
    let (is_live, liked, has_lyrics) = (
        app.is_playing(),
        app.session.liked.contains(&cur.id),
        app.current_track_has_lyrics(),
    );
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let ledger = app.audio.build_ledger(
        &cur,
        &app.session.dsp,
        app.session.volume_mode,
        app.session.volume,
    );
    let tier_label = tier_badge(app.session.locale, ledger.derive_tier());
    let (cur_id_album, cur_id_like) = (cur.id.clone(), cur.id.clone());
    let (z, mono) = (p.m.zoom, app.engine_ui.theme_metrics.mono_font.clone());

    let transport = render_transport(app, p, compact, z, is_live, cx);
    let seek_row = render_seek_row(app, p, cur.wave, cur.duration, progress, mono.clone(), cx);

    let left_max: f32 = if layout.win_w >= 1120.0 {
        268.0
    } else if layout.win_w >= 860.0 {
        216.0
    } else {
        184.0
    };
    let text_max = (left_max - if compact { 82.0 } else { 104.0 }).max(74.0);
    let cover_sz = if compact { 42.0 } else { 50.0 };

    div()
        .h(p.px(layout.player_h))
        .w_full()
        .px(p.px(if compact { 16.0 } else { 28.0 }))
        .bg(p.player)
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(if compact { 14.0 } else { 24.0 }))
        .child(
            div()
                .min_w(p.px(0.0))
                .max_w(p.px(left_max))
                .flex()
                .items_center()
                .gap(p.px(if compact { 9.0 } else { 12.0 }))
                .child(
                    div()
                        .id("now-cover-btn")
                        .size(p.px(cover_sz))
                        .rounded(p.r(8.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .cursor_pointer()
                        .flex_shrink_0()
                        .child(render_cover_fill(
                            cur.cover_path.as_deref(),
                            &cur.id,
                            24.0 * z,
                            f32::from(p.r(8.0)),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.modal = Some(ModalKind::AlbumDetail(cur_id_album.clone()));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .max_w(p.px(text_max))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(if compact { 13.4 } else { 14.4 }))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .truncate()
                                .child(cur.title),
                        )
                        .child(
                            div()
                                .mt(p.px(2.0))
                                .text_size(p.text(12.0))
                                .text_color(p.muted)
                                .truncate()
                                .child(cur.artist),
                        ),
                )
                .child(
                    div()
                        .id("now-like-btn")
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(
                            if liked { "heart-fill" } else { "heart" },
                            15.5 * z,
                            if liked { p.accent } else { p.subtle },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_like(&cur_id_like);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .max_w(p.px(780.0))
                .flex()
                .when(compact, |el| {
                    el.flex_col().items_center().justify_center().gap(p.px(5.0))
                })
                .when(!compact, |el| el.items_center().gap(p.px(20.0)))
                .child(transport)
                .child(seek_row),
        )
        .child(render_right_cluster(
            app,
            p,
            has_lyrics,
            hide_badge_text,
            z,
            mono,
            tier_label,
            cx,
        ))
        .into_any_element()
}
