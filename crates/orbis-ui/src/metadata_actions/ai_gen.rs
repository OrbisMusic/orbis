use crate::state::OrbisApp;
use crate::toast::ToastKind;
use gpui::Context;
use orbis_library::read_local_lyrics;
use orbis_mcp::metadata_gen::{generate_album_metadata, generate_track_metadata};
use orbis_types::{AlbumMetadata, Track, TrackMetadata};

enum AlbumGenEvent {
    Album(Result<AlbumMetadata, String>),
    Track(TrackMetadata),
}

impl OrbisApp {
    pub fn generate_album_metadata_ai(&mut self, cluster_key: String, cx: &mut Context<Self>) {
        if !self.engine_ui.meta.busy_albums.insert(cluster_key.clone()) {
            return;
        }
        let album_tracks: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| t.cluster_key() == cluster_key)
            .cloned()
            .collect();
        if album_tracks.is_empty() {
            self.engine_ui.meta.busy_albums.remove(&cluster_key);
            return;
        }
        let tracks_needing_meta: Vec<Track> = album_tracks
            .iter()
            .filter(|t| !self.engine_ui.meta.track_meta.contains_key(&t.id))
            .take(8)
            .cloned()
            .collect();
        let toast_id = self.toast_loading(format!(
            "Generating AI metadata for \"{}\"... ",
            album_tracks[0].album
        ));

        let (cfg, clis, ck_bg) = (
            self.session.ai.clone(),
            self.ai_ui.clis.clone(),
            cluster_key.clone(),
        );
        let (tx, rx) = async_channel::unbounded::<AlbumGenEvent>();
        self.remote_bridge.spawn_bg(async move {
            let alb_res = generate_album_metadata(&cfg, &clis, &ck_bg, &album_tracks).await;
            let _ = tx.send(AlbumGenEvent::Album(alb_res)).await;
            for tr in &tracks_needing_meta {
                let local = read_local_lyrics(&tr.audio_path);
                if let Ok(tm) = generate_track_metadata(&cfg, &clis, tr, local).await {
                    let _ = tx.send(AlbumGenEvent::Track(tm)).await;
                }
            }
        });

        cx.spawn(async move |this, cx| {
            let (mut album_ok, mut album_err, mut save_err, mut backend, mut lyric_hits) =
                (false, None::<String>, false, String::new(), 0_usize);
            while let Ok(ev) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    match ev {
                        AlbumGenEvent::Album(Ok(meta)) => {
                            backend = meta.generated_by.clone();
                            if app.store.save_album_metadata(&meta).is_err() {
                                save_err = true;
                            }
                            app.engine_ui
                                .meta
                                .album_meta
                                .insert(cluster_key.clone(), meta);
                            album_ok = true;
                        }
                        AlbumGenEvent::Album(Err(e)) => album_err = Some(e),
                        AlbumGenEvent::Track(tm) => {
                            if tm.has_lyrics() {
                                lyric_hits += 1;
                            }
                            if app.store.save_track_metadata(&tm).is_err() {
                                save_err = true;
                            }
                            let id = tm.track_id.clone();
                            app.engine_ui.meta.track_meta.insert(id.clone(), tm);
                            app.engine_ui.meta.refresh_parsed_lyrics(&id);
                        }
                    }
                    cx.notify();
                });
            }
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_albums.remove(&cluster_key);
                if let Some(err) = album_err {
                    app.resolve_toast(toast_id, ToastKind::Error, err);
                } else if !album_ok {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Error,
                        "Background metadata worker stopped unexpectedly",
                    );
                } else if save_err {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Error,
                        "Generated metadata, but failed to save to SQLite",
                    );
                } else if lyric_hits > 0 {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Success,
                        format!(
                            "Album metadata ready via {backend} ({lyric_hits} track lyrics synced)"
                        ),
                    );
                } else {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Success,
                        format!("Album metadata ready via {backend}"),
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn generate_track_metadata_ai(
        &mut self,
        track_id: String,
        open_modal: bool,
        cx: &mut Context<Self>,
    ) {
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
        let toast_id = self.toast_loading(format!(
            "Generating metadata & lyrics for \"{}\"... ",
            track.title
        ));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let (tx, rx) = async_channel::bounded::<Result<TrackMetadata, String>>(1);

        self.remote_bridge.spawn_bg(async move {
            let local = read_local_lyrics(&track.audio_path);
            let _ = tx
                .send(generate_track_metadata(&cfg, &clis, &track, local).await)
                .await;
        });

        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_tracks.remove(&track_id);
                match outcome {
                    Ok(Ok(meta)) => {
                        let (has_lrc, src, by) = (
                            meta.has_lyrics(),
                            meta.lyrics_source.clone().unwrap_or_default(),
                            meta.generated_by.clone(),
                        );
                        let saved = app.store.save_track_metadata(&meta).is_ok();
                        app.engine_ui.meta.track_meta.insert(track_id.clone(), meta);
                        app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                        if !saved {
                            app.resolve_toast(
                                toast_id,
                                ToastKind::Error,
                                "Generated metadata, but failed to save to SQLite",
                            );
                        } else if has_lrc {
                            app.resolve_toast(
                                toast_id,
                                ToastKind::Success,
                                format!("Metadata & lyrics ({src}) ready via {by}"),
                            );
                        } else {
                            app.resolve_toast(
                                toast_id,
                                ToastKind::Success,
                                format!("Track metadata ready via {by}"),
                            );
                        }
                    }
                    Ok(Err(err)) => app.resolve_toast(toast_id, ToastKind::Error, err),
                    Err(_) => app.resolve_toast(
                        toast_id,
                        ToastKind::Error,
                        "Background metadata worker stopped unexpectedly",
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
