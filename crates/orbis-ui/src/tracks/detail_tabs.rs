use super::hover_actions::{bind_row_hover, render_row_hover_actions};
use crate::assets::icon_svg;
use crate::graph_credits_panel::render_album_graph_details;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::metadata_modal::{MetaActionHost, render_empty_prompt, render_lyrics_preview, render_rich_details, render_track_meta_actions};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgba,
};
use orbis_types::library_query::{LibraryQuery, Listing, QuerySort};
use orbis_types::{AlbumGraphDetails, OrbisCommand, OrbisResponse, Track, format_clock};

mod view_state;

/// Rows the Tracks tab draws at most.
// shortcut: albums and box sets stay far below this; window the list (like `page_rows`) if a bigger cluster shows up.
const MAX_SIBLINGS: usize = 2_048;

/// The tracks of `tr`'s album (its cluster), in library order.
pub(super) fn album_query(tr: &Track) -> LibraryQuery {
    LibraryQuery { album_key: Some(tr.cluster_key()), sort: QuerySort::Index, ..LibraryQuery::default() }
}

pub fn render_tracks_tab(app: &OrbisApp, selected: &Track, cur_id: &str, is_live: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let src = &app.pages.detail;
    let total = src.total().unwrap_or(0);
    let shown = usize::try_from(total).unwrap_or(usize::MAX).min(MAX_SIBLINGS);
    let listing = Listing::Tracks(album_query(selected));
    after_render(cx, move |pages, cx| {
        pages.detail.set_listing(listing);
        pages.detail.want(0..shown as u64, cx);
    });
    let count_s = total.to_string();
    // Untagged singles list only themselves; their placeholder album name would mislead.
    let group_name = if selected.has_album() { &selected.album } else { &selected.artist };
    let heading = format!("{} · {}", group_name, tf(app.session.locale, "modal.tracks_count", &[("n", &count_s)]));

    let rows: Vec<AnyElement> = (0..shown)
        .map(|i| {
            // Not read yet: a placeholder of the row's height.
            let Some(tr) = src.row(i as u64) else {
                return div().w_full().h(p.px(54.0)).border_b(p.bw()).border_color(p.row_border).into_any_element();
            };
            let row_key = format!("trd-sib-{i}-{}", tr.id);
            let is_sel = tr.id == selected.id;
            let is_playing = is_live && tr.id == cur_id;
            let is_hovered = app.hovered_track_row.as_deref() == Some(row_key.as_str());
            let liked = app.is_liked(&tr.id);
            let (tid_open, tid_play, tid_play2, tid_like, tid_opt, tid_ai) =
                (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
            let ai_busy = app.engine_ui.meta.busy_tracks.contains(&tr.id);
            let row_bg = if is_sel { Rgba { a: 0.13, ..p.accent } } else { rgba(0x00000000) };

            div()
                .id(SharedString::from(row_key.clone()))
                .relative()
                .w_full()
                .min_h(p.px(54.0))
                .px(p.px(12.0))
                .py(p.px(8.0))
                .bg(row_bg)
                .border_b(p.bw())
                .border_color(p.row_border)
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .cursor_pointer()
                .hover(|s| s.bg(Rgba { a: 0.08, ..p.accent }))
                .on_hover(bind_row_hover(row_key.clone(), cx))
                .child(
                    div()
                        .id(SharedString::from(format!("trd-sib-play-{i}")))
                        .icon_tip(t(app.session.locale, if is_playing { "hero.pause" } else { "track.play" }), p)
                        .size(p.px(28.0))
                        .rounded(p.r(999.0))
                        .bg(if is_sel || is_playing { p.primary_btn } else { rgba(0x00000000) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .child(if is_sel || is_playing {
                            icon_svg(if is_playing { "pause-fill" } else { "play-fill" }, 11.5 * p.m.zoom, p.primary_ink).into_any_element()
                        } else {
                            div().text_size(p.text(12.0)).text_color(p.muted).child((i + 1).to_string()).into_any_element()
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.play_track_in_album(&tid_play);
                            this.invalidate(crate::region_views::Dirty::Queue, cx);
                        })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(13.8))
                        .font_weight(if is_sel || is_playing { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if is_sel || is_playing { p.accent } else { p.ink })
                        .truncate()
                        .child(tr.title.clone()),
                )
                .when(app.layout.content_w >= 720.0, |el| {
                    el.child(div().flex_shrink_0().child(crate::rating::render_rating(app, crate::rating::track_key(&tr.id), 12.0, p, cx)))
                })
                .child(div().w(p.px(44.0)).flex_shrink_0().text_size(p.text(12.2)).text_color(p.muted).child(format_clock(tr.duration)))
                .when(!app.engine_ui.meta.track_meta.contains_key(&tr.id), |el| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("trd-sib-ai-{i}")))
                            .icon_tip(t(app.session.locale, "album.ai_metadata"), p)
                            .size(p.px(30.0))
                            .rounded(p.r(999.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(ai_busy, |el| el.opacity(0.45))
                            .when(!ai_busy, |el| el.cursor_pointer().hover(|s| s.bg(p.active_glass)))
                            .child(icon_svg("sparkles", 14.5 * p.m.zoom, p.accent))
                            // Toast-only: progress and result are reported via the toaster, no modal.
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if this.engine_ui.meta.busy_tracks.contains(&tid_ai) {
                                    this.notify_toast(t(this.session.locale, "meta.already_generating"));
                                } else {
                                    this.generate_track_metadata_ai(tid_ai.clone(), false, cx);
                                }
                                this.invalidate_each(crate::region_views::Dirty::meta(), cx);
                            })),
                    )
                })
                .child(
                    div()
                        .id(SharedString::from(format!("trd-sib-lk-{i}")))
                        .icon_tip(t(app.session.locale, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 14.5 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_like(&tid_like);
                            this.invalidate_each([crate::region_views::Dirty::Track, crate::region_views::Dirty::Library], cx);
                        })),
                )
                .child(
                    crate::popover_menu::ellipsis_btn(format!("trd-sib-opt-{i}"), 30.0, false, false, p)
                        .icon_tip(t(app.session.locale, "tip.more"), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                            this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                        })),
                )
                .when(is_hovered, |el| {
                    el.child(render_row_hover_actions(&row_key, &tr.id, is_playing, 130.0, move |a| a.play_track_in_album(&tid_play2), app, p, cx))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_track_detail(&tid_open, cx);
                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                }))
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.subtle).child(heading))
        .child(div().flex().flex_col().children(rows))
        .into_any_element()
}

pub fn render_credits_tab(app: &OrbisApp, tr: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let busy = app.engine_ui.meta.busy_tracks.contains(&tr.id);
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let meta = app.engine_ui.meta.track_meta.get(&tr.id);
    let parsed_lyrics = app.track_parsed_lyrics(&tr.id);
    // Empty until the core answers (a failed query stays empty).
    let graph = app.tracks_view.cached_track_graph(&tr.id, || {
        let id = tr.id.clone();
        app.audio.request(OrbisCommand::GetAlbumGraph { track_ids: vec![id.clone()] }, move |app, r, cx| {
            if let OrbisResponse::AlbumGraph(g) = r {
                app.tracks_view.store_track_graph(&id, g);
                app.invalidate_each(Dirty::lookups(), cx);
            }
        });
        AlbumGraphDetails::default()
    });
    let graph_section = render_album_graph_details(app, &graph, p, cx);

    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(14.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(tf(loc, "meta.credited_on", &[("title", &tr.title)])))
        .child(render_track_meta_actions(app, tr, MetaActionHost::Detail, p, cx));

    let details = match meta {
        Some(m) => render_rich_details(m, loc, p, cx),
        None => render_empty_prompt(tr, busy, anim_secs, loc, p),
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(controls)
        .when_some(graph_section, |el, sec| el.child(sec))
        .child(details)
        .when_some(parsed_lyrics, |el, (src, parsed)| el.child(render_lyrics_preview(parsed, src, loc, p)))
        .into_any_element()
}
