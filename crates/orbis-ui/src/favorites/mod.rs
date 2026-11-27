mod header;
mod sections;
mod state;

pub use state::FavoritesViewState;

use crate::actions::next_playlist_key;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use header::{render_favorites_collage, render_favorites_header, render_favorites_toolbar};
use orbis_types::Mix;
use sections::{render_albums_section, render_fav_track_row, render_mixes_section};
use state::{FavoritesTab, collect_favorite_albums, collect_favorite_tracks};

impl OrbisApp {
    pub fn queue_all_favorites(&mut self) {
        let loc = self.session.locale;
        let ids: Vec<String> = self
            .session
            .liked
            .iter()
            .rev()
            .filter(|id| self.track_by_id(id).is_some())
            .cloned()
            .collect();
        if ids.is_empty() {
            return;
        }
        let n = ids.len().to_string();
        for id in ids {
            self.session.queue.push(id.clone());
            self.session.base_queue.push(id);
        }
        self.persist();
        self.toast_success(tf(loc, "tracks.queued_all", &[("n", &n)]));
    }

    pub fn play_from_favorites(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids: Vec<String> = collect_favorite_tracks(
            &self.tracks,
            &self.track_index,
            &self.session.liked,
            &self.favorites_view.filter,
            self.favorites_view.sort,
        )
        .into_iter()
        .map(|tr| tr.id.clone())
        .collect();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let source = t(self.session.locale, "nav.favorites").to_string();
        self.start_queue(ids, pos, source, None);
    }

    pub fn save_favorites_as_playlist(&mut self) {
        let loc = self.session.locale;
        let songs: Vec<String> = self
            .session
            .liked
            .iter()
            .rev()
            .filter(|id| self.track_by_id(id).is_some())
            .cloned()
            .collect();
        if songs.is_empty() {
            return;
        }
        let name = format!("{} #{}", t(loc, "nav.favorites"), self.session.playlists.len() + 1);
        let key = next_playlist_key(&self.session.playlists);
        self.session.playlists.push(orbis_types::Playlist { key, name: name.clone(), songs });
        self.persist();
        self.toast_success(tf(loc, "queue.toast_saved_playlist", &[("name", &name)]));
    }
}

pub fn render_favorites_page(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.favorites_view;
    let q = st.filter.trim().to_lowercase();

    let all_fav_tracks = collect_favorite_tracks(&app.tracks, &app.track_index, &app.session.liked, "", st.sort);
    let filtered_tracks_owned = if q.is_empty() {
        None
    } else {
        Some(collect_favorite_tracks(&app.tracks, &app.track_index, &app.session.liked, &st.filter, st.sort))
    };
    let fav_tracks: &[&orbis_types::Track] = filtered_tracks_owned.as_deref().unwrap_or(&all_fav_tracks);
    let all_fav_albums = collect_favorite_albums(&all_fav_tracks);
    let fav_albums = if q.is_empty() { None } else { Some(collect_favorite_albums(fav_tracks)) };
    let shown_albums = fav_albums.as_deref().unwrap_or(&all_fav_albums);
    let all_saved_mixes: Vec<(usize, &Mix)> = app
        .session
        .saved_mixes
        .iter()
        .filter_map(|&idx| app.mixes.get(idx).map(|m| (idx, m)))
        .collect();
    let saved_mixes: Vec<(usize, &Mix)> = all_saved_mixes
        .iter()
        .copied()
        .filter(|(_, m)| {
            q.is_empty()
                || m.first.to_lowercase().contains(&q)
                || m.last.to_lowercase().contains(&q)
                || m.genre.to_lowercase().contains(&q)
        })
        .collect();

    let total_secs: f64 = all_fav_tracks.iter().map(|t| t.duration).sum();
    let visible_ids: Vec<String> = fav_tracks.iter().map(|t| t.id.clone()).collect();
    let vault_empty = all_fav_tracks.is_empty() && all_saved_mixes.is_empty();

    let mut page = div()
        .w_full().pb(px(36.0)).flex().flex_col()
        .child(render_favorites_header(app, visible_ids.clone(), all_fav_tracks.len(), all_saved_mixes.len(), total_secs, p, cx));

    if vault_empty {
        return page.child(render_empty_vault(app, p, cx)).into_any_element();
    }

    page = page
        .child(render_favorites_collage(app, &all_fav_tracks, p, cx))
        .child(render_favorites_toolbar(app, (all_fav_tracks.len(), all_fav_albums.len(), all_saved_mixes.len()), p, cx));

    let cur_id = app.current_track().map(|t| t.id.as_str()).unwrap_or("");
    let is_live = app.is_playing();
    let show_album = app.layout.show_track_row_album();
    let show_format = app.layout.content_w >= 840.0;
    let row_cap = st.visible_cap();
    let render_fav_rows = |cx: &mut Context<OrbisApp>| {
        let shown = fav_tracks.len().min(row_cap);
        let remaining = fav_tracks.len().saturating_sub(shown);
        let rows: Vec<AnyElement> = fav_tracks[..shown]
            .iter()
            .enumerate()
            .map(|(i, tr)| render_fav_track_row(i, tr, tr.id == cur_id, is_live && tr.id == cur_id, show_album, show_format, p, cx))
            .collect();
        div()
            .border_t_1().border_color(p.edge).flex().flex_col()
            .children(rows)
            .when(remaining > 0, |el| {
                el.child(
                    div()
                        .id("favs-show-more")
                        .mt(px(12.0)).h(px(34.0)).px(px(16.0)).rounded(px(999.0))
                        .bg(p.card).border_1().border_color(p.edge)
                        .flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
                        .child(format!("Show more (+{remaining})"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.favorites_view.visible_limit = this.favorites_view.visible_cap() + 100;
                            cx.notify();
                        })),
                )
            })
    };

    match st.tab {
        FavoritesTab::All => {
            if fav_tracks.is_empty() && saved_mixes.is_empty() {
                page = page.child(render_empty_filtered(app, p, cx));
            } else {
                if !saved_mixes.is_empty() {
                    page = page.child(render_mixes_section(app, &saved_mixes, true, p, cx));
                }
                if !fav_tracks.is_empty() {
                    let rows_box = render_fav_rows(cx);
                    page = page.child(
                        div().w_full().flex().flex_col()
                            .when(!saved_mixes.is_empty(), |el| {
                                el.child(div().mb(px(8.0)).text_size(px(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "favs.loved_tracks").to_uppercase()))
                            })
                            .child(rows_box),
                    );
                }
            }
        }
        FavoritesTab::Tracks => {
            if fav_tracks.is_empty() {
                page = page.child(if q.is_empty() { render_empty_tab(app, "favs.no_tracks", p, cx) } else { render_empty_filtered(app, p, cx) });
            } else {
                page = page.child(render_fav_rows(cx));
            }
        }
        FavoritesTab::Albums => {
            if shown_albums.is_empty() {
                page = page.child(if q.is_empty() { render_empty_tab(app, "favs.no_albums", p, cx) } else { render_empty_filtered(app, p, cx) });
            } else {
                page = page.child(render_albums_section(app, shown_albums, p, cx));
            }
        }
        FavoritesTab::Mixes => {
            if saved_mixes.is_empty() {
                page = page.child(if q.is_empty() { render_empty_tab(app, "favs.no_mixes", p, cx) } else { render_empty_filtered(app, p, cx) });
            } else {
                page = page.child(render_mixes_section(app, &saved_mixes, false, p, cx));
            }
        }
    }

    page.into_any_element()
}

fn render_empty_vault(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full().mt(px(12.0)).py(px(56.0)).px(px(24.0)).rounded(px(16.0))
        .bg(p.card).border_1().border_color(p.edge)
        .flex().flex_col().items_center().justify_center().gap(px(12.0))
        .child(div().size(px(58.0)).rounded(px(16.0)).bg(p.active_glass).border_1().border_color(p.badge_border).flex().items_center().justify_center().child(icon_svg("heart", 26.0, p.accent)))
        .child(div().text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "favs.empty_title")))
        .child(div().max_w(px(420.0)).text_size(px(13.2)).text_color(p.muted).child(t(loc, "modal.favorites_empty")))
        .child(
            div().mt(px(6.0)).flex().flex_wrap().items_center().justify_center().gap(px(10.0))
                .child(
                    div().id("favs-empty-tracks").h(px(36.0)).px(px(16.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                        .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.opacity(0.92))
                        .child(icon_svg("music-2", 14.0, p.primary_ink))
                        .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "favs.browse_tracks")))
                        .on_click(cx.listener(|this, _, _, cx| { this.open_tracks(); cx.notify(); })),
                )
                .child(
                    div().id("favs-empty-albums").h(px(36.0)).px(px(16.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                        .flex().items_center().gap(px(7.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("disc-3", 14.0, p.accent))
                        .child(div().text_size(px(12.8)).text_color(p.ink).child(t(loc, "favs.browse_albums")))
                        .on_click(cx.listener(|this, _, _, cx| { this.open_albums(); cx.notify(); })),
                ),
        )
        .into_any_element()
}

fn render_empty_filtered(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full().py(px(44.0)).flex().flex_col().items_center().justify_center().gap(px(10.0))
        .child(div().text_size(px(14.0)).text_color(p.muted).child(t(loc, "favs.empty_filtered")))
        .child(
            div().id("favs-empty-clear").h(px(30.0)).px(px(12.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                .flex().items_center().cursor_pointer().text_size(px(12.2)).text_color(p.ink)
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(t(loc, "albums.clear_filters"))
                .on_click(cx.listener(|this, _, _, cx| { this.favorites_view.clear_filter(); cx.notify(); })),
        )
        .into_any_element()
}

fn render_empty_tab(app: &OrbisApp, key: &'static str, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full().py(px(44.0)).flex().flex_col().items_center().justify_center().gap(px(10.0))
        .child(div().text_size(px(13.8)).text_color(p.muted).child(t(loc, key)))
        .child(
            div().id("favs-tab-explore").h(px(30.0)).px(px(12.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                .flex().items_center().cursor_pointer().text_size(px(12.2)).text_color(p.ink)
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(t(loc, "favs.explore_home"))
                .on_click(cx.listener(|this, _, _, cx| { this.go_home(); cx.notify(); })),
        )
        .into_any_element()
}
