use super::hover_actions::{bind_row_hover, render_row_hover_actions};
use super::state::{TrackDetailTab, TracksViewState};
use crate::assets::icon_svg;
use crate::graph_credits_panel::render_album_graph_details;
use crate::i18n::{t, tf};
use crate::metadata_modal::{MetaActionHost, render_empty_prompt, render_lyrics_preview, render_rich_details, render_track_meta_actions};
use crate::region_views::Dirty;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgba,
};
use orbis_types::{AlbumGraphDetails, OrbisCommand, OrbisResponse, Track, format_clock};
use std::sync::Arc;

impl TracksViewState {
    pub fn open_detail(&mut self, current_nav: &ActiveNav, track_id: &str) {
        let already_in_detail = *current_nav == ActiveNav::Tracks && self.selected_track.is_some();
        if !already_in_detail {
            self.detail_return_nav = (*current_nav != ActiveNav::Tracks).then(|| current_nav.clone());
        }
        self.selected_track = Some(track_id.to_string());
        self.detail_tab = TrackDetailTab::Tracks;
    }

    pub fn close_detail(&mut self) -> Option<ActiveNav> {
        self.selected_track = None;
        self.detail_return_nav.take()
    }

    /// Cached indices of all tracks sharing `selected_id`'s album cluster (`O(1)` on frame redraws).
    pub fn sibling_indices(&self, tracks: &[Track], rev: u64, selected_id: &str) -> Arc<Vec<usize>> {
        let fp = Self::tracks_fingerprint(tracks, rev).max(1);
        {
            let c = self.cache.borrow();
            if c.sib_key.0 == fp && c.sib_key.1 == selected_id {
                return Arc::clone(&c.siblings);
            }
        }
        let indices: Vec<usize> = tracks
            .iter()
            .find(|t| t.id == selected_id)
            .map(|seed| {
                let target = seed.cluster_key();
                tracks.iter().enumerate().filter(|(_, t)| t.cluster_key() == target).map(|(i, _)| i).collect()
            })
            .unwrap_or_default();
        let arc = Arc::new(indices);
        let mut c = self.cache.borrow_mut();
        c.sib_key = (fp, selected_id.to_string());
        c.siblings = Arc::clone(&arc);
        arc
    }

    /// Cached graph credits for `track_id` so UI ticks never issue blocking SQLite queries per frame.
    pub fn cached_track_graph(&self, track_id: &str, fetch: impl FnOnce() -> AlbumGraphDetails) -> Arc<AlbumGraphDetails> {
        {
            let c = self.cache.borrow();
            if c.graph_id == track_id
                && let Some(ref g) = c.graph
            {
                return Arc::clone(g);
            }
        }
        let arc = Arc::new(fetch());
        let mut c = self.cache.borrow_mut();
        c.graph_id = track_id.to_string();
        c.graph = Some(Arc::clone(&arc));
        arc
    }

    /// The core's answer to a `cached_track_graph` fetch, kept only while that track is still the cached one.
    pub fn store_track_graph(&self, track_id: &str, g: AlbumGraphDetails) {
        let mut c = self.cache.borrow_mut();
        if c.graph_id == track_id {
            c.graph = Some(Arc::new(g));
        }
    }
}

pub fn render_tracks_tab(app: &OrbisApp, selected: &Track, cur_id: &str, is_live: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let sib_indices = app.tracks_view.sibling_indices(&app.tracks, app.tracks_rev, &selected.id);
    let count_s = sib_indices.len().to_string();
    // Untagged singles list only themselves; their placeholder album name would mislead.
    let group_name = if selected.has_album() { &selected.album } else { &selected.artist };
    let heading = format!("{} · {}", group_name, tf(app.session.locale, "modal.tracks_count", &[("n", &count_s)]));

    let rows: Vec<AnyElement> = sib_indices
        .iter()
        .filter_map(|&idx| app.tracks.get(idx))
        .enumerate()
        .map(|(i, tr)| {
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
                            cx.notify();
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
                                cx.notify();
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
                            cx.notify();
                        })),
                )
                .child(
                    crate::popover_menu::ellipsis_btn(format!("trd-sib-opt-{i}"), 30.0, false, false, p)
                        .icon_tip(t(app.session.locale, "tip.more"), p)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                            cx.notify();
                        })),
                )
                .when(is_hovered, |el| {
                    el.child(render_row_hover_actions(&row_key, &tr.id, is_playing, 130.0, move |a| a.play_track_in_album(&tid_play2), app, p, cx))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_track_detail(&tid_open, cx);
                    cx.notify();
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
