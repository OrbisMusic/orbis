use super::state::filter_add_candidates;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::{Playlist, format_clock};

pub fn render_add_tracks_panel(app: &OrbisApp, pl: &Playlist, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let q = &app.playlist_view.add_query;
    let fp = crate::tracks::TracksViewState::tracks_fingerprint(&app.tracks, app.tracks_rev);
    let cands = app.playlist_view.add_cache.get((fp, q, &pl.key, pl.songs.len()), || filter_add_candidates(&app.tracks, &pl.songs, q, 8));
    let pl_key = pl.key.clone();

    let rows: Vec<AnyElement> = cands
        .iter()
        .map(|&(ti, already)| {
            let tr = &app.tracks[ti];
            let (tid, key_add) = (tr.id.clone(), pl_key.clone());
            div()
                .id(SharedString::from(format!("pl-cand-{}", tr.id)))
                .w_full()
                .h(p.px(48.0))
                .px(p.px(10.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .hover(|s| s.bg(gpui::Rgba { a: 0.08, ..p.accent }))
                .child(div().size(p.px(34.0)).rounded(p.r(5.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_track_cover(tr, p.r(5.0))))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                        .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                )
                .child(div().text_size(p.text(11.6)).text_color(p.muted).flex_shrink_0().child(format_clock(tr.duration)))
                .child(
                    div()
                        .id(SharedString::from(format!("pl-cand-add-{}", tr.id)))
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .bg(if already { p.active_glass } else { p.primary_btn })
                        .border(p.bw())
                        .border_color(if already { p.badge_border } else { rgba(0x00000000) })
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .child(icon_svg(if already { "check" } else { "plus" }, 12.5 * p.m.zoom, if already { p.accent } else { p.primary_ink }))
                        .child(
                            div()
                                .text_size(p.text(11.6))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if already { p.accent } else { p.primary_ink })
                                .child(t(loc, if already { "playlist.added_btn" } else { "playlist.add_btn" })),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !already {
                                this.add_track_to_playlist(&key_add, &tid);
                                cx.notify();
                            }
                        })),
                )
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .mb(p.px(18.0))
        .p(p.px(14.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex_1()
                        .h(p.px(34.0))
                        .px(p.px(11.0))
                        .rounded(p.r(9.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.accent)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(icon_svg("search", 13.5 * p.m.zoom, p.accent))
                        .child(crate::text_field::field_text(q, t(loc, "playlist.add_placeholder"), true, 13.0, p).text_size(p.text(12.6)))
                        .when(!q.is_empty(), |el| {
                            el.child(
                                div()
                                    .id("pl-add-q-clr")
                                    .icon_tip(t(loc, "tip.clear"), p)
                                    .size(p.px(18.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.playlist_view.add_query.clear();
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .id("pl-add-close")
                        .icon_tip(t(loc, "tip.close"), p)
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 15.0 * p.m.zoom, p.subtle))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playlist_view.add_drawer_open = false;
                            this.playlist_view.add_query.clear();
                            cx.notify();
                        })),
                ),
        )
        .when(rows.is_empty(), |el| el.child(div().py(p.px(14.0)).text_size(p.text(12.6)).text_color(p.muted).child(t(loc, "playlist.no_candidates"))))
        .when(!rows.is_empty(), |el| el.child(div().flex().flex_col().gap(p.px(2.0)).children(rows)))
        .into_any_element()
}
