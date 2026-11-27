pub mod state;
mod table;
mod toolbar;

pub use state::{TrackFilterColumn, TracksPopover, TracksViewState};

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::{build_shuffled_queue, fresh_shuffle_seed};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use state::TrackColumnVisibility;
use table::{render_empty_state, render_table_header, render_track_table_row};
use toolbar::{render_focus_panel, render_tracks_header, render_tracks_toolbar};

impl OrbisApp {
    pub fn visible_track_ids(&self) -> Vec<String> {
        self.tracks_view
            .filter_and_sort(&self.tracks, &self.session.liked)
            .into_iter()
            .map(|(_, tr)| tr.id.clone())
            .collect()
    }

    pub fn play_tracks_view(&mut self, shuffle: bool) {
        let ids = self.visible_track_ids();
        if ids.is_empty() {
            return;
        }
        let source = t(self.session.locale, "tracks.title").to_string();
        if shuffle {
            let seed = fresh_shuffle_seed();
            let anchor = (seed as usize) % ids.len();
            let shuffled = build_shuffled_queue(&ids, anchor, seed);
            self.start_queue(shuffled, 0, source, None);
        } else {
            self.start_queue(ids, 0, source, None);
        }
    }

    pub fn play_from_tracks_view(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids = self.visible_track_ids();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let source = t(self.session.locale, "tracks.title").to_string();
        self.start_queue(ids, pos, source, None);
    }

    pub fn enqueue_tracks_view(&mut self) {
        let ids = self.visible_track_ids();
        if ids.is_empty() {
            return;
        }
        let count = ids.len().to_string();
        self.session.queue.extend(ids.iter().cloned());
        self.session.base_queue.extend(ids);
        self.persist();
        self.toast_success(tf(self.session.locale, "tracks.queued_all", &[("n", &count)]));
    }
}

pub fn render_tracks_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let filtered = app.tracks_view.filter_and_sort(&app.tracks, &app.session.liked);
    let cur_id = app.current_track().map(|tr| tr.id.as_str()).unwrap_or("");
    let is_live = app.audio.is_playing();
    let popover = app.tracks_view.popover;

    let mut rows = Vec::with_capacity(filtered.len());
    for (idx, (_, tr)) in filtered.iter().enumerate() {
        let is_cur = tr.id == cur_id;
        let liked = app.session.liked.contains(&tr.id);
        rows.push(render_track_table_row(
            tr,
            idx + 1,
            is_cur,
            is_cur && is_live,
            liked,
            app,
            p,
            cx,
        ));
    }

    div()
        .id("tracks-page")
        .relative()
        .w_full()
        .min_h_full()
        .pb(px(40.0))
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            if this.tracks_view.popover.is_some() || this.tracks_view.active_search.is_some() {
                this.tracks_view.close_popovers();
                this.tracks_view.active_search = None;
                cx.notify();
            }
        }))
        .child(render_tracks_header(app, filtered.len(), app.tracks.len(), p, cx))
        .child(render_tracks_toolbar(app, p, cx))
        .when(app.tracks_view.focus_open, |el| el.child(render_focus_panel(app, p, cx)))
        .child(render_table_header(app, p, cx))
        .when(rows.is_empty(), |el| el.child(render_empty_state(!app.tracks.is_empty(), p, app, cx)))
        .when(!rows.is_empty(), |el| el.child(div().w_full().flex().flex_col().children(rows)))
        .when_some(popover, |el, kind| el.child(render_tracks_popover(app, kind, p, cx)))
        .into_any_element()
}

fn render_tracks_popover(
    app: &OrbisApp,
    kind: TracksPopover,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let top_px = match kind {
        TracksPopover::PlayMenu => 92.0,
        TracksPopover::Columns => {
            if app.tracks_view.focus_open { 286.0 } else { 190.0 }
        }
    };

    let card_children: Vec<AnyElement> = match kind {
        TracksPopover::PlayMenu => {
            let seed_id = app.current_track().map(|tr| tr.id.clone()).unwrap_or_default();
            vec![
                pop_action("pm-play", "play-fill", t(loc, "hero.play"), p, |a| a.play_tracks_view(false), cx),
                pop_action("pm-shuf", "shuffle", t(loc, "tracks.shuffle_all"), p, |a| a.play_tracks_view(true), cx),
                pop_action("pm-queue", "list-music", t(loc, "tracks.add_all_queue"), p, OrbisApp::enqueue_tracks_view, cx),
                pop_action("pm-radio", "orbit", t(loc, "tracks.orbit_radio"), p, move |a| a.start_orbit_radio_from(&seed_id), cx),
            ]
        }
        TracksPopover::Columns => {
            let cols = app.tracks_view.columns;
            let entries: [(&'static str, &'static str, bool, fn(&mut TrackColumnVisibility)); 6] = [
                ("col-idx", "#", cols.index, |c| c.index = !c.index),
                ("col-len", t(loc, "tracks.col_length"), cols.length, |c| c.length = !c.length),
                ("col-art", t(loc, "tracks.col_artist"), cols.artist, |c| c.artist = !c.artist),
                ("col-alb", t(loc, "tracks.col_album"), cols.album, |c| c.album = !c.album),
                ("col-fmt", t(loc, "tracks.col_format"), cols.format, |c| c.format = !c.format),
                ("col-gen", t(loc, "tracks.col_genre"), cols.genre, |c| c.genre = !c.genre),
            ];
            let mut items: Vec<AnyElement> = entries
                .into_iter()
                .map(|(id, lbl, on, toggle)| {
                    div()
                        .id(id)
                        .w_full()
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(
                            div()
                                .size(px(15.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(on, |el| el.child(icon_svg("check", 14.0, p.accent))),
                        )
                        .child(div().text_size(px(13.0)).text_color(if on { p.ink } else { p.subtle }).child(lbl))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            toggle(&mut this.tracks_view.columns);
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            items.push(div().h(px(1.0)).my(px(4.0)).bg(p.edge).into_any_element());
            items.push(pop_action("col-reset", "repeat", t(loc, "tracks.reset_columns"), p, |a| {
                a.tracks_view.columns = TrackColumnVisibility::default();
            }, cx));
            items
        }
    };

    div()
        .id("tracks-popover-card")
        .absolute()
        .top(px(top_px))
        .right_0()
        .w(px(218.0))
        .p(px(7.0))
        .rounded(px(12.0))
        .bg(p.modal)
        .border_1()
        .border_color(p.edge)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(card_children)
        .into_any_element()
}

fn pop_action(
    id: &'static str,
    ico: &'static str,
    label: &'static str,
    p: Palette,
    action: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(ico, 14.5, p.accent))
        .child(div().text_size(px(13.0)).text_color(p.ink).child(label))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.tracks_view.close_popovers();
            action(this);
            cx.notify();
        }))
        .into_any_element()
}
