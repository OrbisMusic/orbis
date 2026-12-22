use super::{saved_album, with_measured};
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::toast::ToastKind;
use gpui::Context;
use orbis_mcp::metadata_gen::generate_track_metadata;
use orbis_types::{OrbisCommand, OrbisResponse, ParsedLyrics, QueryRequest, TagPatch, TrackMetadata};

impl OrbisApp {
    pub fn open_track_metadata(&mut self, track_id: &str, cx: &mut Context<'_, Self>) {
        self.probe_local_lyrics_async(track_id.to_string(), cx);
        self.modal = Some(ModalKind::TrackMetadata(track_id.to_string()));
    }

    /// Probes `.lrc` / embedded tag lyrics off the GPUI UI thread so slow external/NAS drives never stall frames.
    pub fn probe_local_lyrics_async(&mut self, track_id: String, cx: &mut Context<'_, Self>) {
        if self.engine_ui.meta.local_lyrics.contains_key(&track_id) || !self.engine_ui.meta.probing_lyrics.insert(track_id.clone()) {
            return;
        }
        let Some(path) = self.track_by_id(&track_id).map(|t| t.audio_path.clone()) else {
            self.engine_ui.meta.probing_lyrics.remove(&track_id);
            return;
        };
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let found = queries.ask(|r| QueryRequest::LocalLyrics(path, r)).await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.probing_lyrics.remove(&track_id);
                app.engine_ui.meta.insert_local_lyrics(track_id.clone(), found);
                app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                app.invalidate_each(Dirty::meta(), cx);
            });
        })
        .detach();
    }

    /// A track's profile for a render: one never read is read by the event loop (`ask_track_meta`), and its landing
    /// repaints.
    pub fn track_meta(&self, track_id: &str) -> Option<&orbis_types::TrackMetadata> {
        self.woken(self.engine_ui.meta.tracks.lookup(track_id))
    }

    /// An album's dossier for a render, read like [`Self::track_meta`].
    pub fn album_meta(&self, cluster_key: &str) -> Option<&orbis_types::AlbumMetadata> {
        self.woken(self.engine_ui.meta.albums.lookup(cluster_key))
    }

    /// An artist's profile for a render, read like [`Self::track_meta`].
    pub fn artist_meta(&self, artist_key: &str) -> Option<&orbis_types::ArtistMetadata> {
        self.woken(self.engine_ui.meta.artists.lookup(artist_key))
    }

    fn woken<'a, T>(&self, (meta, wake): (Option<&'a T>, bool)) -> Option<&'a T> {
        if wake {
            let _ = self.wake_tx.try_send(());
        }
        meta
    }

    /// Reads the profiles renders looked up and missed.
    pub(crate) fn ask_track_meta(&mut self, cx: &mut Context<'_, Self>) {
        self.ask_page_profiles(cx);
        let ids = self.engine_ui.meta.tracks.take_missed();
        if ids.is_empty() {
            return;
        }
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let found = queries.ask(|r| orbis_types::QueryRequest::TrackMeta(ids.clone(), r)).await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.track_meta_landed(&ids, found);
                use crate::region_views::Dirty;
                app.invalidate_each([Dirty::Library, Dirty::Layer(crate::render_counters::LayerKind::Karaoke)], cx);
            });
        })
        .detach();
    }

    fn ask_page_profiles(&mut self, cx: &mut Context<'_, Self>) {
        let (albums, artists) = (self.engine_ui.meta.albums.take_missed(), self.engine_ui.meta.artists.take_missed());
        if albums.is_empty() && artists.is_empty() {
            return;
        }
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let found_albums = queries.ask(|r| QueryRequest::AlbumMeta(albums.clone(), r)).await.unwrap_or_default();
            let found_artists = queries.ask(|r| QueryRequest::ArtistMeta(artists.clone(), r)).await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.albums.landed(&albums, found_albums);
                app.engine_ui.meta.artists.landed(&artists, found_artists);
                app.invalidate_each(Dirty::meta(), cx);
            });
        })
        .detach();
    }

    pub fn track_parsed_lyrics(&self, track_id: &str) -> Option<(&str, &ParsedLyrics)> {
        // Lyrics come with the profile: a profile not read yet is read now.
        let _ = self.track_meta(track_id);
        self.engine_ui.meta.parsed_lyrics.get(track_id).map(|(src, p)| (src.as_str(), p.as_ref()))
    }
    pub fn track_has_lyrics(&self, track_id: &str) -> bool {
        let _ = self.track_meta(track_id);
        self.engine_ui.meta.parsed_lyrics.contains_key(track_id)
    }
    pub fn current_track_has_lyrics(&self) -> bool {
        self.current_track().is_some_and(|t| self.track_has_lyrics(&t.id))
    }

    pub fn toggle_karaoke(&mut self, cx: &mut Context<'_, Self>) {
        if self.karaoke_open {
            self.karaoke_open = false;
            return;
        }
        if let Some(id) = self.current_track().map(|t| t.id.clone()) {
            self.probe_local_lyrics_async(id, cx);
        }
        self.close_modal();
        self.close_avatar_menu();
        self.close_output_picker();
        self.karaoke_open = true;
        self.visualizer.open = false;
    }

    pub fn generate_track_metadata_ai(&mut self, track_id: String, open_modal: bool, cx: &mut Context<'_, Self>) {
        if open_modal {
            self.open_track_metadata(&track_id, cx);
        }
        if !self.engine_ui.meta.busy_tracks.insert(track_id.clone()) {
            return;
        }
        let Some(track) = self.track_by_id(&track_id).cloned() else {
            self.engine_ui.meta.busy_tracks.remove(&track_id);
            return;
        };
        let toast_id = self.toast_loading(tf(self.session.locale, "toast.meta_track_generating", &[("title", &track.title)]));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let album = self.engine_ui.meta.albums.get(&track.cluster_key()).cloned();
        let (tx, rx) = async_channel::bounded::<Result<TrackMetadata, String>>(1);

        let queries = self.queries.clone();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.remote_bridge.spawn_bg(async move {
            let local = queries.ask(|r| QueryRequest::LocalLyrics(track.audio_path.clone(), r)).await;
            let album = match album {
                None => saved_album(&queries, &track.cluster_key()).await,
                read => read,
            };
            let keys = orbis_mcp::keychain::acoustid_keys();
            let mut result = generate_track_metadata(&cfg, &clis, &track, local, &orbis_types::app_support_dir(), album.as_ref(), keys.as_ref())
                .await
                .map_err(|e| e.to_string());
            if let Ok(ref mut m) = result {
                with_measured(&queries, std::slice::from_mut(m)).await;
            }
            let _ = tx.send(result).await;
        });
        let ckey = format!("track:{track_id}");
        self.engine_ui.meta.cancels.insert(ckey.clone(), (std::sync::Arc::clone(&cancel), toast_id, Vec::new()));

        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            // The metadata shows at once; the "ready" toast waits for the write.
            let pending = this.update(cx, |app, cx| {
                app.engine_ui.meta.cancels.remove(&ckey);
                app.engine_ui.meta.busy_tracks.remove(&track_id);
                let pending = match outcome {
                    Ok(Ok(meta)) => {
                        let (has_lrc, src, by) = (meta.has_lyrics(), meta.lyrics_source.clone().unwrap_or_default(), meta.generated_by.clone());
                        let write = app.writes.write(orbis_types::StoreWrite::TrackMetadata(meta.clone()));
                        app.engine_ui.meta.insert_track_meta(meta);
                        app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                        Some((write, has_lrc, src, by))
                    }
                    Ok(Err(err)) => {
                        app.resolve_toast(toast_id, ToastKind::Error, err);
                        None
                    }
                    Err(_) => {
                        app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_worker_stopped"));
                        None
                    }
                };
                app.invalidate_each(Dirty::meta(), cx);
                pending
            });
            let Ok(Some((write, has_lrc, src, by))) = pending else { return };
            let saved = write.await.is_ok();
            let _ = this.update(cx, |app, cx| {
                if !saved {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_save_failed"));
                } else if has_lrc {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_track_ready_lyrics", &[("src", &src), ("by", &by)]));
                } else {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_track_ready", &[("by", &by)]));
                }
                app.invalidate_each(Dirty::meta(), cx);
            });
        })
        .detach();
    }

    pub fn apply_track_metadata_tags(&mut self, track_id: &str) {
        let Some(meta) = self.engine_ui.meta.track_meta(track_id).cloned() else { return };
        let Some(orig) = self.track_by_id(track_id).cloned() else { return };
        let Some(genre) = meta.genre.as_deref().map(str::trim).filter(|g| !g.is_empty() && *g != orig.genre) else {
            self.notify_toast(t(self.session.locale, "toast.meta_tags_up_to_date"));
            return;
        };
        let patch = TagPatch { track_id: orig.id.clone(), title: None, artist: None, album: None, genre: Some(genre.to_string()) };
        let genre = genre.to_string();
        self.audio.request(OrbisCommand::StageTagEdits { patches: vec![patch], dry_run: false }, move |app, r, _| match r {
            OrbisResponse::TagPreview { applied: true, .. } => {
                let mut tr = orig;
                tr.genre.clone_from(&genre);
                app.store_write(orbis_types::StoreWrite::UserTracks(vec![tr]), move |app, res| match res {
                    Ok(_) => app.toast_success(tf(app.session.locale, "toast.meta_genre_applied", &[("genre", &genre)])),
                    Err(_) => app.toast_error(t(app.session.locale, "toast.meta_tag_persist_failed")),
                });
            }
            OrbisResponse::Error { message, .. } => app.toast_error(message),
            _ => {}
        });
    }

    /// Reads the analyzer's BPM/key of the track page that opens: its strip shows them while it has no AI profile.
    pub(crate) fn read_measured(&mut self, track_id: String, cx: &mut Context<'_, Self>) {
        self.engine_ui.meta.measured = None;
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let Some(Some((bpm, key))) = queries.ask(|r| orbis_types::QueryRequest::Measured(track_id.clone(), r)).await else { return };
            let _ = this.update(cx, |app, cx| {
                if app.tracks_view.selected_track.as_deref() == Some(track_id.as_str()) {
                    app.engine_ui.meta.measured = Some((track_id, bpm, key));
                    app.invalidate_each(Dirty::meta(), cx);
                }
            });
        })
        .detach();
    }
}
