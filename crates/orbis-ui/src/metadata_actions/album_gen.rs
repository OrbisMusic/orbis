use super::merge::{keep_known_lyrics, merge_album_rerun, merge_track_rerun};
use super::{lyrics_of, saved_album, with_measured};
use crate::i18n::{t, tf};
use crate::library_view::{album_tracks_query, read_query_tracks};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::toast::ToastKind;
use futures_util::StreamExt;
use gpui::Context;
use orbis_mcp::metadata_gen::{AlbumIdentity, generate_album_bundle, generate_album_tracks};
use orbis_types::{AlbumMetadata, Credit, OrbisCommand, OrbisResponse, QueryRequest, Track, TrackMetadata};
use std::collections::HashMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Tracks of one album the generators read (box sets are far smaller).
const MAX_ALBUM_TRACKS: u64 = 2_048;

enum AlbumGenEvent {
    /// The new dossier and the saved one it replaces.
    Album(Result<Box<(AlbumMetadata, Option<AlbumMetadata>)>, String>),
    Track(Box<TrackMetadata>),
    Credits(Vec<Credit>),
    BatchFailed(String),
}

impl OrbisApp {
    /// Album dossier plus metadata for the album's tracks that have none yet.
    pub fn generate_album_metadata_ai(&mut self, cluster_key: String, cx: &mut Context<'_, Self>) {
        self.run_album_generation(cluster_key, false, cx);
    }

    /// Album dossier plus fresh metadata for every track of the album, replacing what they had.
    pub fn generate_album_tracks_ai(&mut self, cluster_key: String, cx: &mut Context<'_, Self>) {
        self.run_album_generation(cluster_key, true, cx);
    }

    fn run_album_generation(&mut self, cluster_key: String, every_track: bool, cx: &mut Context<'_, Self>) {
        if !self.engine_ui.meta.busy_albums.insert(cluster_key.clone()) {
            return;
        }
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let tracks = read_query_tracks(&queries, album_tracks_query(&cluster_key), MAX_ALBUM_TRACKS).await.unwrap_or_default();
            // What the catalog holds now: which tracks have a profile, and what a rerun merges into (lyrics kept).
            let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
            let existing = queries.ask(|r| QueryRequest::TrackMeta(ids, r)).await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                if app.engine_ui.meta.busy_albums.contains(&cluster_key) {
                    if tracks.is_empty() {
                        app.engine_ui.meta.busy_albums.remove(&cluster_key);
                    } else {
                        app.start_album_generation(cluster_key, every_track, tracks, existing, cx);
                    }
                }
            });
        })
        .detach();
    }

    fn start_album_generation(
        &mut self,
        cluster_key: String,
        every_track: bool,
        album_tracks: Vec<Track>,
        existing: HashMap<String, TrackMetadata>,
        cx: &mut Context<'_, Self>,
    ) {
        // Tracks per LLM call (more overflows the output budget) and tracks-only calls in flight at once.
        const BATCH: usize = 8;
        const PARALLEL: usize = 3;
        // Tracks already being generated on their own are left to that run.
        let tracks_needing_meta: Vec<Track> = album_tracks
            .iter()
            .filter(|t| (every_track || !existing.contains_key(&t.id)) && !self.engine_ui.meta.busy_tracks.contains(&t.id))
            // The dossier buttons stay one LLM call; only "AI All Tracks" runs every batch.
            .take(if every_track { usize::MAX } else { BATCH })
            .cloned()
            .collect();
        let busy_ids: Vec<String> = tracks_needing_meta.iter().map(|t| t.id.clone()).collect();
        self.engine_ui.meta.busy_tracks.extend(busy_ids.iter().cloned());
        let toast_id = self.toast_loading(tf(
            self.session.locale,
            "toast.meta_album_generating",
            &[("album", &album_tracks[0].album), ("n", &tracks_needing_meta.len().to_string())],
        ));
        let (cfg, clis, ck_bg) = (self.session.ai.clone(), self.ai_ui.clis.clone(), cluster_key.clone());
        let shown = self.engine_ui.meta.albums.get(&cluster_key).cloned();
        let (tx, rx) = async_channel::unbounded::<AlbumGenEvent>();
        let queries = self.queries.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        self.remote_bridge.spawn_bg(async move {
            let ids: Vec<String> = album_tracks.iter().map(|t| t.id.clone()).collect();
            let facts = queries.ask(|r| QueryRequest::TagFacts(ids.clone(), r)).await.unwrap_or_default();
            let year = queries.ask(|r| QueryRequest::MostCommonYear(ids, r)).await;
            let saved = match shown {
                None => saved_album(&queries, &ck_bg).await,
                read => read,
            };
            let pinned = saved.as_ref().and_then(|m| m.pinned_release.clone());
            let ident = AlbumIdentity { facts, pinned, acoustid_keys: orbis_mcp::keychain::acoustid_keys(), year };
            // First batch: dossier + catalog lookup + its tracks, in one call (an empty batch makes the dossier alone).
            let mut batches = tracks_needing_meta.chunks(BATCH);
            let first = batches.next().unwrap_or(&[]);
            let album = match generate_album_bundle(
                &cfg,
                &clis,
                &ck_bg,
                &album_tracks,
                first,
                &lyrics_of(&queries, first).await,
                &orbis_types::app_support_dir(),
                &ident,
            )
            .await
            {
                Ok(bundle) => {
                    let _ = tx.send(AlbumGenEvent::Album(Ok(Box::new((bundle.album.clone(), saved))))).await;
                    if !bundle.credits.is_empty() {
                        let _ = tx.send(AlbumGenEvent::Credits(bundle.credits)).await;
                    }
                    let mut profiles = bundle.tracks;
                    with_measured(&queries, &mut profiles).await;
                    for tm in profiles {
                        let _ = tx.send(AlbumGenEvent::Track(Box::new(tm))).await;
                    }
                    bundle.album
                }
                Err(err) => {
                    let _ = tx.send(AlbumGenEvent::Album(Err(err.to_string()))).await;
                    return;
                }
            };
            // The rest: tracks-only prompts that reuse that dossier, a few in flight at once.
            // Owned batches: borrowed chunks trip the Send check of the spawned future.
            let rest: Vec<Vec<Track>> = batches.map(<[Track]>::to_vec).collect();
            let mut rest = futures_util::stream::iter(rest.into_iter().enumerate())
                .map(|(i, batch)| {
                    let (cfg, clis, album, queries) = (&cfg, &clis, &album, &queries);
                    async move { (i + 2, generate_album_tracks(cfg, clis, album, &batch, &lyrics_of(queries, &batch).await).await) }
                })
                .buffer_unordered(PARALLEL);
            while let Some((n, res)) = rest.next().await
                && !cancel_bg.load(Ordering::Relaxed)
            {
                match res {
                    Ok(mut tms) => {
                        with_measured(&queries, &mut tms).await;
                        for tm in tms {
                            let _ = tx.send(AlbumGenEvent::Track(Box::new(tm))).await;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(AlbumGenEvent::BatchFailed(format!("batch {n}: {err}"))).await;
                    }
                }
            }
        });
        // Credits are saved from the loop below, which waits for the core's answer off the UI thread.
        self.engine_ui.meta.cancels.insert(format!("album:{cluster_key}"), (Arc::clone(&cancel), toast_id, busy_ids.clone()));
        let core = (!self.audio.is_remote()).then(|| self.audio.handle());
        cx.spawn(async move |this, cx| {
            let (mut album_ok, mut album_err, mut save_err, mut backend, mut lyric_hits) = (false, None::<String>, false, String::new(), 0_usize);
            let mut batch_errs: Vec<String> = Vec::new();
            while let Ok(ev) = rx.recv().await {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let AlbumGenEvent::Credits(credits) = ev {
                    let resp = match &core {
                        Some(core) => core.send(OrbisCommand::SaveTrackCredits { credits }).await,
                        None => OrbisResponse::Ok { message: "dispatched".into() },
                    };
                    let _ = this.update(cx, |app, cx| {
                        match resp {
                            OrbisResponse::Error { .. } => save_err = true,
                            _ => {
                                let queries = app.queries.clone();
                                app.audio.when(async move { queries.ask(QueryRequest::ClassicalGraph).await }, |app, g, cx| {
                                    if let Some(g) = g {
                                        app.classical_graph = g;
                                        app.invalidate_each(Dirty::meta(), cx);
                                    }
                                });
                                app.engine_ui.ipc_cache.borrow_mut().clear();
                                // Composers / Compositions caches key on tracks_rev.
                                app.tracks_rev = app.tracks_rev.wrapping_add(1);
                            }
                        }
                        app.invalidate_each(Dirty::meta(), cx);
                    });
                    continue;
                }
                let written = this.update(cx, |app, cx| {
                    let mut write = None;
                    match ev {
                        AlbumGenEvent::Album(Ok(found)) => {
                            let (meta, saved) = *found;
                            let meta = merge_album_rerun(meta, app.engine_ui.meta.albums.get(&cluster_key).or(saved.as_ref()));
                            backend = meta.generated_by.clone();
                            write = Some(app.writes.write(orbis_types::StoreWrite::AlbumMetadata(meta.clone())));
                            app.engine_ui.meta.albums.insert(cluster_key.clone(), meta);
                            album_ok = true;
                        }
                        AlbumGenEvent::Album(Err(e)) => album_err = Some(e),
                        AlbumGenEvent::BatchFailed(e) => batch_errs.push(e),
                        AlbumGenEvent::Track(tm) => {
                            let old = existing.get(&tm.track_id).cloned();
                            let mut tm = merge_track_rerun(*tm, old.as_ref());
                            keep_known_lyrics(&mut tm, old.as_ref());
                            if tm.has_lyrics() {
                                lyric_hits += 1;
                            }
                            write = Some(app.writes.write(orbis_types::StoreWrite::TrackMetadata(tm.clone())));
                            let id = tm.track_id.clone();
                            app.engine_ui.meta.busy_tracks.remove(&id);
                            app.engine_ui.meta.insert_track_meta(tm);
                            app.engine_ui.meta.refresh_parsed_lyrics(&id);
                        }
                        // Additive (INSERT OR REPLACE): saved above, before this update.
                        AlbumGenEvent::Credits(_) => {}
                    }
                    app.invalidate_each(Dirty::meta(), cx);
                    write
                });
                if let Ok(Some(write)) = written
                    && write.await.is_err()
                {
                    save_err = true;
                }
            }
            let _ = this.update(cx, |app, cx| {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                app.engine_ui.meta.cancels.remove(&format!("album:{cluster_key}"));
                app.engine_ui.meta.busy_albums.remove(&cluster_key);
                busy_ids.iter().for_each(|id| _ = app.engine_ui.meta.busy_tracks.remove(id));
                if let Some(err) = album_err {
                    app.resolve_toast(toast_id, ToastKind::Error, err);
                } else if !album_ok {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_worker_stopped"));
                } else if save_err {
                    app.resolve_toast(toast_id, ToastKind::Error, t(app.session.locale, "toast.meta_save_failed"));
                } else if !batch_errs.is_empty() {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Error,
                        tf(app.session.locale, "toast.meta_album_partial", &[("n", &batch_errs.len().to_string()), ("errors", &batch_errs.join("; "))]),
                    );
                } else if lyric_hits > 0 {
                    app.resolve_toast(
                        toast_id,
                        ToastKind::Success,
                        tf(app.session.locale, "toast.meta_album_ready_lyrics", &[("by", &backend), ("n", &lyric_hits.to_string())]),
                    );
                } else {
                    app.resolve_toast(toast_id, ToastKind::Success, tf(app.session.locale, "toast.meta_album_ready", &[("by", &backend)]));
                }
                app.invalidate_each(Dirty::meta(), cx);
            });
        })
        .detach();
    }
}
