use crate::artists::state::artist_key;
use crate::i18n::{t, tf};
use crate::library_view::{artist_tracks_query, read_query_tracks};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::toast::ToastKind;
use gpui::Context;
use orbis_mcp::metadata_gen::{ArtistContext, generate_artist_metadata};
use orbis_types::ArtistMetadata;

/// Tracks of one artist the profile prompt is built from (an artist has far fewer).
const MAX_ARTIST_TRACKS: u64 = 5_000;

/// Library facts handed to the artist dossier generator (owned, so they can cross into the background task).
pub struct ArtistGenRequest {
    pub key: String,
    pub name: String,
    pub genres: Vec<String>,
    pub albums: Vec<String>,
    pub track_titles: Vec<String>,
}

impl OrbisApp {
    /// Reads the albums and titles of artist `key` from the catalog, then generates the artist's AI profile; nothing
    /// happens once the artist left the library.
    pub fn request_artist_metadata_ai(&mut self, key: String, name: String, genres: Vec<String>, cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let Some(tracks) = read_query_tracks(&queries, artist_tracks_query(&key), MAX_ARTIST_TRACKS).await.filter(|t| !t.is_empty()) else { return };
            let mut albums: Vec<String> = tracks.iter().map(|t| t.album.clone()).collect();
            albums.sort();
            albums.dedup();
            let req = ArtistGenRequest { key, name, genres, albums, track_titles: tracks.into_iter().map(|t| t.title).collect() };
            let _ = this.update(cx, |app, cx| {
                app.generate_artist_metadata_ai(req, cx);
                app.invalidate_each(Dirty::meta(), cx);
            });
        })
        .detach();
    }

    pub fn generate_artist_metadata_ai(&mut self, req: ArtistGenRequest, cx: &mut Context<'_, Self>) {
        if !self.engine_ui.meta.busy_artists.insert(req.key.clone()) {
            return;
        }
        let toast_id = self.toast_loading(tf(self.session.locale, "toast.meta_artist_building", &[("name", &req.name)]));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let (tx, rx) = async_channel::bounded::<Result<ArtistMetadata, String>>(1);
        let key = req.key.clone();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.remote_bridge.spawn_bg(async move {
            let ctx = ArtistContext { artist_key: &req.key, name: &req.name, genres: &req.genres, albums: &req.albums, track_titles: &req.track_titles };
            let _ = tx.send(generate_artist_metadata(&cfg, &clis, &ctx, &orbis_types::app_support_dir()).await.map_err(|e| e.to_string())).await;
        });
        let ckey = format!("artist:{key}");
        self.engine_ui.meta.cancels.insert(ckey.clone(), (std::sync::Arc::clone(&cancel), toast_id, Vec::new()));
        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            // The profile shows at once; the "ready" toast waits for the writes.
            let pending = this.update(cx, |app, cx| {
                app.engine_ui.meta.cancels.remove(&ckey);
                app.engine_ui.meta.busy_artists.remove(&key);
                let pending = match outcome {
                    Ok(Ok(meta)) => {
                        let by = meta.generated_by.clone();
                        let mut writes = vec![app.writes.write(orbis_types::StoreWrite::ArtistMetadata(meta.clone()))];
                        // Verified new name: the profile also lives under the merged artist's key, and the
                        // raw-key copy stays as the alias that renames the tracks on every launch.
                        let renamed = meta.canonical_name.as_deref().map(|c| (c.trim().to_string(), artist_key(c))).filter(|(_, k)| *k != key);
                        if let Some((_, new_key)) = &renamed {
                            let copy = ArtistMetadata { artist_key: new_key.clone(), ..meta.clone() };
                            writes.push(app.writes.write(orbis_types::StoreWrite::ArtistMetadata(copy.clone())));
                            app.engine_ui.meta.artist_meta.insert(new_key.clone(), copy);
                        }
                        app.engine_ui.meta.artist_meta.insert(key.clone(), meta);
                        if let Some((name, _)) = renamed {
                            app.toast_success(tf(app.session.locale, "toast.meta_artist_renamed", &[("name", &name)]));
                        }
                        Some((writes, by))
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
            let Ok(Some((writes, by))) = pending else { return };
            let mut saved = true;
            for w in writes {
                saved &= w.await.is_ok();
            }
            let _ = this.update(cx, |app, cx| {
                if saved {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_artist_ready", &[("by", &by)]));
                } else {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_artist_save_failed"));
                }
                app.invalidate_each(Dirty::meta(), cx);
            });
        })
        .detach();
    }
}
