use super::state::{DownloadState, PreviewStatus, ReleaseExpandState, SearchViewState};
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_catalog::{DownloadRequest, OnlineItem, ReleaseTrack, TransferEvent, default_downloads_dir, fetch_preview_clip};
use orbis_db::OrbisStore;
use orbis_deck::NativeSlot;
use orbis_types::OrbisCommand;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

impl OrbisApp {
    pub fn preview_online_item(&mut self, item: OnlineItem, cx: &mut Context<'_, Self>) {
        if self.search_view.preview.active_id() == Some(item.id.as_str()) {
            self.stop_online_preview();
            return;
        }
        if let Some(url) = item.preview_url.clone() {
            self.start_online_preview(item.id, item.title, item.artist, url, item.format.extension().to_string(), cx);
        } else if let Some(ia_id) = item.ia_identifier.clone() {
            if let Some(ReleaseExpandState::Loaded(tracks)) = self.search_view.expanded_releases.get(&ia_id).cloned() {
                if let Some(first) = tracks.first() {
                    self.start_online_preview(
                        item.id,
                        first.title.clone(),
                        first.artist.clone(),
                        first.preview_url.clone(),
                        first.preview_format.extension().to_string(),
                        cx,
                    );
                }
            } else {
                self.load_release_tracks(ia_id, Some(super::ops::ReleaseFollowUp::PreviewFirst), cx);
            }
        }
    }

    pub fn start_online_preview(&mut self, id: String, title: String, artist: String, url: String, ext: String, cx: &mut Context<'_, Self>) {
        if self.remote_bridge.is_remote_client() {
            self.toast_error(t(self.session.locale, "search.preview_remote_unsupported"));
            return;
        }
        if self.search_view.preview.active_id() == Some(id.as_str()) {
            self.stop_online_preview();
            return;
        }
        if self.is_dop_locked() {
            self.toast_error(t(self.session.locale, "search.preview_dop_locked"));
            return;
        }
        self.stop_live_radio(true);
        self.search_view.preview_gen = self.search_view.preview_gen.wrapping_add(1);
        let pv_gen = self.search_view.preview_gen;
        self.search_view.preview = PreviewStatus::Buffering { id: id.clone(), title: title.clone(), artist: artist.clone() };
        let cache_dir = OrbisStore::app_support_dir().join("preview-cache");
        let (tx, rx) = async_channel::bounded(1);
        self.remote_bridge.spawn_bg(async move {
            let _ = tx.send(fetch_preview_clip(&url, &ext, &cache_dir).await.map_err(|e| e.to_string())).await;
        });
        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                if app.search_view.preview_gen != pv_gen {
                    return;
                }
                match outcome {
                    Ok(Ok(path)) => app.audio.preview_file(&path, move |app, res, cx| {
                        // Stopped or replaced while the core loaded it.
                        if app.search_view.preview_gen != pv_gen {
                            return;
                        }
                        match res {
                            Ok(()) => app.search_view.preview = PreviewStatus::Playing { id, title, artist },
                            Err(err) => {
                                app.search_view.preview = PreviewStatus::Idle;
                                app.toast_error(err);
                            }
                        }
                        // The search page shows the preview.
                        app.invalidate(Dirty::Local(ViewKey::Slot(NativeSlot::Stage)), cx);
                    }),
                    Ok(Err(err)) => {
                        app.search_view.preview = PreviewStatus::Idle;
                        app.toast_error(err);
                    }
                    Err(_) => {
                        app.search_view.preview = PreviewStatus::Idle;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn stop_online_preview(&mut self) {
        self.search_view.preview_gen = self.search_view.preview_gen.wrapping_add(1);
        self.search_view.preview = PreviewStatus::Idle;
        self.audio.stop_preview();
    }

    pub fn clear_online_preview_ui(&mut self) {
        if self.search_view.preview.active_id().is_some() {
            self.search_view.preview_gen = self.search_view.preview_gen.wrapping_add(1);
            self.search_view.preview = PreviewStatus::Idle;
        }
    }

    pub fn download_online_item(&mut self, item: OnlineItem, cx: &mut Context<'_, Self>) {
        if let Some(url) = item.download_url.clone() {
            let req = DownloadRequest {
                title: item.title.clone(),
                artist: item.artist.clone(),
                album: item.album.clone(),
                genre: item.genre.clone(),
                track_num: None,
                format: item.format.clone(),
                download_url: url,
                cover_url: item.cover_url.clone(),
                license: item.license.clone(),
                source_label: item.source.badge().into(),
            };
            self.start_track_download(item.id, req, cx);
        } else if let Some(ia_id) = item.ia_identifier.clone() {
            if let Some(ReleaseExpandState::Loaded(tracks)) = self.search_view.expanded_releases.get(&ia_id).cloned() {
                if tracks.len() == 1 {
                    self.download_release_track(&item, &tracks[0], cx);
                } else {
                    self.download_full_release(&item, &tracks, cx);
                }
            } else {
                self.load_release_tracks(ia_id, Some(super::ops::ReleaseFollowUp::DownloadIfSingle(item)), cx);
            }
        }
    }

    pub fn download_release_track(&mut self, parent: &OnlineItem, tr: &ReleaseTrack, cx: &mut Context<'_, Self>) {
        let req = DownloadRequest {
            title: tr.title.clone(),
            artist: tr.artist.clone(),
            album: tr.album.clone(),
            genre: if tr.genre.is_empty() { parent.genre.clone() } else { tr.genre.clone() },
            track_num: tr.track_num,
            format: tr.format.clone(),
            download_url: tr.download_url.clone(),
            cover_url: parent.cover_url.clone(),
            license: parent.license.clone(),
            source_label: parent.source.badge().into(),
        };
        self.start_track_download(tr.id.clone(), req, cx);
    }

    pub fn download_full_release(&mut self, parent: &OnlineItem, tracks: &[ReleaseTrack], cx: &mut Context<'_, Self>) {
        let total_bytes: u64 = tracks.iter().filter_map(|t| t.file_size_bytes).sum();
        if SearchViewState::needs_album_confirm(total_bytes) && self.search_view.confirm_album_id.as_deref() != Some(parent.id.as_str()) {
            self.search_view.confirm_album_id = Some(parent.id.clone());
            return;
        }
        self.search_view.confirm_album_id = None;
        self.search_view.local_index.sync(&self.tracks, self.tracks_rev);
        for tr in tracks {
            let already = self.search_view.local_index.find_existing(&tr.artist, &tr.album, &tr.title, tr.track_num, &tr.format).is_some();
            if !already && !self.search_view.downloads.contains_key(&tr.id) {
                self.download_release_track(parent, tr, cx);
            }
        }
    }

    pub fn cancel_download(&mut self, id: &str) {
        if let Some(DownloadState::Queued { cancel } | DownloadState::Downloading { cancel, .. }) = self.search_view.downloads.get(id) {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn start_track_download(&mut self, id: String, req: DownloadRequest, cx: &mut Context<'_, Self>) {
        if matches!(self.search_view.downloads.get(&id), Some(DownloadState::Queued { .. } | DownloadState::Downloading { .. } | DownloadState::Tagging)) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.search_view.downloads.insert(id.clone(), DownloadState::Queued { cancel: Arc::clone(&cancel) });
        let downloader = self.search_view.downloader.clone();
        let base_dir = default_downloads_dir();
        let (tx, rx) = async_channel::unbounded();
        let cancel_bg = Arc::clone(&cancel);
        let title_for_toast = req.title.clone();
        self.remote_bridge.spawn_bg(async move {
            downloader.download_track(req, base_dir, cancel_bg, tx).await;
        });

        cx.spawn(async move |this, cx| {
            while let Ok(ev) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    match ev {
                        TransferEvent::Queued => {
                            app.search_view.downloads.insert(id.clone(), DownloadState::Queued { cancel: Arc::clone(&cancel) });
                        }
                        TransferEvent::Progress { done, total } => {
                            app.search_view.downloads.insert(id.clone(), DownloadState::Downloading { done, total, cancel: Arc::clone(&cancel) });
                        }
                        TransferEvent::Tagging => {
                            app.search_view.downloads.insert(id.clone(), DownloadState::Tagging);
                        }
                        TransferEvent::Completed { track } => {
                            let track = *track;
                            let remote_only = app.remote_bridge.is_remote_client();
                            let write = orbis_types::StoreWrite::UserTracks(vec![track.clone()]);
                            if !remote_only {
                                app.audio.dispatch(OrbisCommand::IngestTracks { tracks: vec![track.clone()], append_to_queue: false });
                            }
                            if !app.track_index.contains_key(&track.id) {
                                app.track_index.insert(track.id.clone(), app.tracks.len());
                                std::sync::Arc::make_mut(&mut app.tracks).push(track.clone());
                                app.tracks_rev = app.tracks_rev.wrapping_add(1);
                            }
                            app.search_view.downloads.insert(id.clone(), DownloadState::Completed { track_id: track.id, remote_only });
                            let title = title_for_toast.clone();
                            app.store_write(write, move |app, res| {
                                let loc = app.session.locale;
                                if res.is_err() {
                                    app.toast_error(t(loc, "toast.save_tracks_failed"));
                                } else {
                                    app.toast_success(tf(loc, "search.toast_downloaded", &[("title", &title)]));
                                }
                            });
                        }
                        TransferEvent::Cancelled => {
                            app.search_view.downloads.remove(&id);
                            app.notify_toast(t(app.session.locale, "search.toast_cancelled"));
                        }
                        TransferEvent::Failed(msg) => {
                            app.search_view.downloads.insert(id.clone(), DownloadState::Failed(msg.clone()));
                            app.toast_error(msg);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
