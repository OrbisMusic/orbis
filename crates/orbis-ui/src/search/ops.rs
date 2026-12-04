use super::state::{ReleaseExpandState, SearchScope};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::{ActiveNav, OrbisApp};
use gpui::{Context, Timer};
use orbis_catalog::{OnlineItem, fetch_online_thumb, fetch_release_tracks, search_all};
use orbis_deck::NativeSlot;
use orbis_types::{OrbisCommand, OrbisResponse};
use std::time::Duration;

pub(crate) const SEARCH_DEBOUNCE_MS: u64 = 500;
const MAX_RECENT_SEARCHES: usize = 8;

#[allow(clippy::large_enum_variant)] // built once per user click
pub(super) enum ReleaseFollowUp {
    PreviewFirst,
    DownloadIfSingle(OnlineItem),
}

impl OrbisApp {
    pub fn open_search(&mut self, initial_query: Option<String>, cx: &mut Context<'_, Self>) {
        self.reset_overlays();
        self.nav = ActiveNav::Search;
        self.search_view.input_focused = true;
        if let Some(q) = initial_query {
            self.search_view.set_query_end(q);
            self.on_search_query_changed(true, cx);
        } else {
            let len = self.search_view.query.len();
            self.search_view.selected_range = len..len;
            self.search_view.selection_reversed = false;
            if !self.search_view.query.trim().is_empty() && self.search_view.online_items.is_empty() {
                self.on_search_query_changed(true, cx);
            }
        }
    }

    pub fn on_search_query_changed(&mut self, immediate: bool, cx: &mut Context<'_, Self>) {
        let q = self.search_view.query.trim().to_string();
        if q.is_empty() {
            self.search_view.clear_query();
            return;
        }
        self.search_view.request_gen = self.search_view.request_gen.wrapping_add(1);
        let req_gen = self.search_view.request_gen;
        self.search_view.confirm_album_id = None;
        if immediate {
            self.search_view.marked_range = None;
            self.execute_committed_search(q, req_gen, cx);
            return;
        }

        let delay = Duration::from_millis(SEARCH_DEBOUNCE_MS);
        cx.spawn(async move |this, cx| {
            Timer::after(delay).await;
            let _ = this.update(cx, |app, cx| {
                if app.search_view.is_stale_gen(req_gen) {
                    return;
                }
                let latest = app.search_view.query.trim().to_string();
                if latest.is_empty() {
                    app.search_view.clear_query();
                } else if latest != app.search_view.committed_query {
                    app.execute_committed_search(latest, req_gen, cx);
                }
                app.invalidate(crate::region_views::Dirty::stage_page(), cx);
            });
        })
        .detach();
    }

    fn execute_committed_search(&mut self, q: String, req_gen: u64, cx: &mut Context<'_, Self>) {
        self.search_view.committed_query = q.clone();
        if !self.remote_bridge.is_remote_client() {
            self.audio.request(OrbisCommand::Search { query: q.clone(), limit: 30 }, move |app, r, cx| {
                if app.search_view.is_stale_gen(req_gen) {
                    return;
                }
                if let OrbisResponse::Search(hits) = r {
                    app.search_view.offline_hits = hits;
                    app.search_view.offline_hits_rev = app.search_view.offline_hits_rev.wrapping_add(1);
                    // The search page shows the hits.
                    app.invalidate(Dirty::Local(ViewKey::Slot(NativeSlot::Stage)), cx);
                }
            });
        } else {
            self.search_view.offline_hits.clear();
        }
        self.search_view.offline_hits_rev = self.search_view.offline_hits_rev.wrapping_add(1);

        if self.search_view.scope == SearchScope::Offline {
            self.search_view.online_loading = false;
            self.record_recent_search(&q);
            return;
        }

        self.search_view.online_loading = true;
        let filter = self.search_view.filter();
        let (tx, rx) = async_channel::bounded(1);
        let q_bg = q.clone();
        self.remote_bridge.spawn_bg(async move {
            let _ = tx.send(search_all(&q_bg, filter, 14).await).await;
        });

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app.search_view.is_stale_gen(req_gen) {
                        return;
                    }
                    app.search_view.online_loading = false;
                    let thumb_urls: Vec<String> = res.items.iter().filter_map(|i| i.cover_url.clone()).collect();
                    app.search_view.online_items = res.items;
                    app.search_view.provider_statuses = res.statuses;
                    app.record_recent_search(&q);
                    app.fetch_online_thumbs(thumb_urls, cx);
                    app.invalidate(crate::region_views::Dirty::stage_page(), cx);
                });
            }
        })
        .detach();
    }

    pub fn record_recent_search(&mut self, raw: &str) {
        let q = raw.trim();
        if q.len() < 2 {
            return;
        }
        self.session.recent_searches.retain(|s| !s.eq_ignore_ascii_case(q));
        self.session.recent_searches.insert(0, q.to_string());
        self.session.recent_searches.truncate(MAX_RECENT_SEARCHES);
        self.mark_persist_dirty();
    }

    pub fn remove_recent_search(&mut self, target: &str) {
        self.session.recent_searches.retain(|s| s != target);
        self.mark_persist_dirty();
    }

    fn fetch_online_thumbs(&mut self, urls: Vec<String>, cx: &mut Context<'_, Self>) {
        let cache_dir = orbis_types::OrbisPaths::current().online_thumbs;
        for url in urls.into_iter().take(18) {
            if self.search_view.thumbs.contains_key(&url) || !self.search_view.thumbs_pending.insert(url.clone()) {
                continue;
            }
            let (tx, rx) = async_channel::bounded(1);
            let dir = cache_dir.clone();
            let u_bg = url.clone();
            self.remote_bridge.spawn_bg(async move {
                let _ = tx.send(fetch_online_thumb(&u_bg, &dir).await.ok()).await;
            });
            cx.spawn(async move |this, cx| {
                let outcome = rx.recv().await.ok().flatten();
                let _ = this.update(cx, |app, cx| {
                    app.search_view.thumbs_pending.remove(&url);
                    if let Some(path) = outcome {
                        app.search_view.thumbs.insert(url, path);
                        app.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }
                });
            })
            .detach();
        }
    }

    pub fn toggle_release_expand(&mut self, identifier: String, cx: &mut Context<'_, Self>) {
        if self.search_view.expanded_releases.contains_key(&identifier) {
            self.search_view.expanded_releases.remove(&identifier);
            return;
        }
        self.load_release_tracks(identifier, None, cx);
    }

    pub(super) fn load_release_tracks(&mut self, identifier: String, follow_up: Option<ReleaseFollowUp>, cx: &mut Context<'_, Self>) {
        if matches!(self.search_view.expanded_releases.get(&identifier), Some(ReleaseExpandState::Loading)) {
            return;
        }
        self.search_view.expanded_releases.insert(identifier.clone(), ReleaseExpandState::Loading);
        let (tx, rx) = async_channel::bounded(1);
        let id_bg = identifier.clone();
        self.remote_bridge.spawn_bg(async move {
            let _ = tx.send(fetch_release_tracks(&id_bg).await.map_err(|e| e.to_string())).await;
        });
        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                if !app.search_view.expanded_releases.contains_key(&identifier) {
                    return;
                }
                match outcome {
                    Ok(Ok(tracks)) => {
                        let tracks_clone = tracks.clone();
                        app.search_view.expanded_releases.insert(identifier.clone(), ReleaseExpandState::Loaded(tracks));
                        if let Some(action) = follow_up {
                            match action {
                                ReleaseFollowUp::PreviewFirst => {
                                    if let Some(first) = tracks_clone.first() {
                                        app.start_online_preview(
                                            format!("ia:{identifier}"),
                                            first.title.clone(),
                                            first.artist.clone(),
                                            first.preview_url.clone(),
                                            first.preview_format.extension().to_string(),
                                            cx,
                                        );
                                    } else {
                                        app.toast_error(t(app.session.locale, "search.no_playable_tracks"));
                                    }
                                }
                                ReleaseFollowUp::DownloadIfSingle(item) => {
                                    if tracks_clone.len() == 1 {
                                        app.download_release_track(&item, &tracks_clone[0], cx);
                                    } else if tracks_clone.is_empty() {
                                        app.toast_error(t(app.session.locale, "search.no_playable_tracks"));
                                    }
                                }
                            }
                        }
                    }
                    Ok(Err(msg)) => {
                        app.search_view.expanded_releases.insert(identifier, ReleaseExpandState::Error(msg));
                    }
                    Err(_) => {
                        app.search_view.expanded_releases.insert(identifier, ReleaseExpandState::Error("Worker interrupted".into()));
                    }
                }
                app.invalidate(crate::region_views::Dirty::stage_page(), cx);
            });
        })
        .detach();
    }
}
