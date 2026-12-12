use super::merge::{keep_known_lyrics, merge_album_rerun, merge_track_rerun, preserve_ai_album, preserve_ai_track};
use super::with_measured;
use crate::metadata_actions::MetadataUiState;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use futures_util::future::join_all;
use futures_util::stream::StreamExt;
use gpui::Context;
use orbis_mcp::metadata_gen::{AlbumIdentity, AlbumMetadataBundle, enrich_album_online, enrich_artist_online, enrich_missing_tracks_lyrics};
use orbis_types::catalog_keys::artist_key;
use orbis_types::{AlbumMetadata, ArtistMetadata, Credit, OrbisCommand, PinnedRelease, QueryHandle, QueryRequest, StoreWrite, Track, TrackMetadata};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// Max concurrent album/artist online enrichments (MusicBrainz calls serialize via `MB_NEXT_SLOT`, while
/// iTunes, Cover Art Archive, and LRCLIB run in parallel across all slots).
const ENRICH_CONCURRENCY: usize = 12;
const MAX_BUFFERED_ALBUMS: usize = 32;

enum EnrichJob {
    Album { cluster_key: String, tracks: Vec<Track>, tracks_needing_meta: Vec<Track>, pinned: Option<PinnedRelease> },
    AlbumLyrics { album: Box<AlbumMetadata>, tracks_needing_meta: Vec<Track> },
    Artist { artist_key: String, name: String, genres: Vec<String> },
}

/// Track updates carry the profiles the catalog held (`saved_profiles`), which they merge into.
enum EnrichEvent {
    AlbumBundle(AlbumMetadataBundle, HashMap<String, TrackMetadata>),
    Tracks(Vec<TrackMetadata>, HashMap<String, TrackMetadata>),
    Artist(ArtistMetadata),
}

pub(crate) struct AutoEnrichSession {
    job_tx: async_channel::Sender<EnrichJob>,
    buffered: Vec<(String, Vec<Track>)>,
    seen_albums: HashSet<String>,
    seen_artists: HashSet<String>,
}

impl AutoEnrichSession {
    /// Starts the background worker pool and UI persistence loop for a library scan.
    pub(crate) fn start(app: &OrbisApp, cx: &mut Context<'_, OrbisApp>) -> Self {
        let (job_tx, job_rx) = async_channel::bounded::<EnrichJob>(256);
        let (ev_tx, ev_rx) = async_channel::bounded::<EnrichEvent>(128);
        let queries = app.queries.clone();
        let media_dir = orbis_types::app_support_dir();

        app.remote_bridge.spawn_bg(async move {
            let acoustid_key = Arc::new(orbis_mcp::keychain::acoustid_key());
            run_worker_pool(job_rx, ev_tx, queries, acoustid_key, media_dir).await;
        });

        let core = (!app.audio.is_remote()).then(|| app.audio.handle());
        cx.spawn(async move |this, cx| {
            while let Ok(ev) = ev_rx.recv().await {
                let Ok((pending, credits)) = this.update(cx, |app, cx| apply_event(app, ev, cx)) else { continue };
                for w in pending {
                    let _ = w.await;
                }
                if !credits.is_empty()
                    && let Some(core) = &core
                {
                    let _ = core.send(OrbisCommand::SaveTrackCredits { credits }).await;
                    let _ = this.update(cx, |app, _cx| {
                        let q = app.queries.clone();
                        app.audio.when(async move { q.ask(QueryRequest::ClassicalGraph).await }, |app, g, cx| {
                            if let Some(g) = g {
                                app.classical_graph = g;
                                app.invalidate_each(Dirty::meta(), cx);
                            }
                        });
                        app.engine_ui.ipc_cache.borrow_mut().clear();
                        app.tracks_rev = app.tracks_rev.wrapping_add(1);
                    });
                }
            }
        })
        .detach();

        Self { job_tx, buffered: Vec::new(), seen_albums: HashSet::new(), seen_artists: HashSet::new() }
    }

    /// Buffers scanned tracks by album and flushes completed albums to the enrichment worker pool.
    pub(crate) fn push_batch(&mut self, app: &OrbisApp, tracks: &[Track]) {
        for tr in tracks {
            if let Some((old_ck, old_tracks)) = buffer_track(&mut self.buffered, tr, MAX_BUFFERED_ALBUMS)
                && let Some(job) = build_album_job(&app.engine_ui.meta, &mut self.seen_albums, old_ck, old_tracks)
            {
                let _ = self.job_tx.try_send(job);
            }
            let ak = artist_key(&tr.artist);
            if !ak.is_empty() && !is_placeholder_artist(&tr.artist) && !app.engine_ui.meta.artist_meta.contains_key(&ak) && self.seen_artists.insert(ak.clone())
            {
                let genres = if tr.genre.trim().is_empty() { Vec::new() } else { vec![tr.genre.clone()] };
                let _ = self.job_tx.try_send(EnrichJob::Artist { artist_key: ak, name: tr.artist.clone(), genres });
            }
        }
    }

    /// Flushes all remaining buffered albums when the scan completes.
    pub(crate) fn finish(mut self, app: &OrbisApp) {
        for (ck, tracks) in std::mem::take(&mut self.buffered) {
            if let Some(job) = build_album_job(&app.engine_ui.meta, &mut self.seen_albums, ck, tracks) {
                let _ = self.job_tx.try_send(job);
            }
        }
        self.job_tx.close();
    }
}

fn is_placeholder_artist(name: &str) -> bool {
    let t = name.trim();
    t.eq_ignore_ascii_case("unknown artist") || t.eq_ignore_ascii_case("various artists")
}

fn is_placeholder_album(name: &str) -> bool {
    let t = name.trim();
    t.is_empty() || t.eq_ignore_ascii_case("unknown album") || t.eq_ignore_ascii_case("local library")
}

fn buffer_track(buffered: &mut Vec<(String, Vec<Track>)>, tr: &Track, cap: usize) -> Option<(String, Vec<Track>)> {
    let ck = tr.cluster_key();
    if let Some(pos) = buffered.iter().position(|(k, _)| k == &ck) {
        buffered[pos].1.push(tr.clone());
        return None;
    }
    let evicted = (buffered.len() >= cap).then(|| buffered.remove(0));
    buffered.push((ck, vec![tr.clone()]));
    evicted
}

fn build_album_job(meta: &MetadataUiState, seen_albums: &mut HashSet<String>, cluster_key: String, tracks: Vec<Track>) -> Option<EnrichJob> {
    let lead = tracks.first()?;
    // Tracks that already have lyrics are dropped by the worker, which reads their saved profiles (`needing_lyrics`).
    let tracks_needing_meta: Vec<Track> = tracks.iter().filter(|t| !meta.busy_tracks.contains(&t.id)).cloned().collect();
    if let Some(existing) = meta.album_meta.get(&cluster_key).filter(|a| a.online_source.is_some()) {
        return (!tracks_needing_meta.is_empty()).then(|| EnrichJob::AlbumLyrics { album: Box::new(existing.clone()), tracks_needing_meta });
    }
    let pinned = meta.album_meta.get(&cluster_key).and_then(|a| a.pinned_release.clone());
    if !seen_albums.insert(cluster_key.clone()) || (pinned.is_none() && is_placeholder_album(&lead.album)) {
        let stub = AlbumMetadata { cluster_key, album_title: lead.album.clone(), artist: lead.artist.clone(), ..Default::default() };
        return (!tracks_needing_meta.is_empty()).then_some(EnrichJob::AlbumLyrics { album: Box::new(stub), tracks_needing_meta });
    }
    Some(EnrichJob::Album { cluster_key, tracks, tracks_needing_meta, pinned })
}

type PendingWrite = Pin<Box<dyn Future<Output = anyhow::Result<bool>> + 'static>>;

fn apply_event(app: &mut OrbisApp, ev: EnrichEvent, cx: &mut Context<'_, OrbisApp>) -> (Vec<PendingWrite>, Vec<Credit>) {
    let out = match ev {
        EnrichEvent::AlbumBundle(bundle, saved) => {
            let mut pending: Vec<PendingWrite> = Vec::with_capacity(1 + bundle.tracks.len());
            let ck = bundle.album.cluster_key.clone();
            let old = app.engine_ui.meta.album_meta.get(&ck);
            let mut merged_album = merge_album_rerun(bundle.album, old);
            preserve_ai_album(&mut merged_album, old);
            pending.push(Box::pin(app.writes.write(StoreWrite::AlbumMetadata(merged_album.clone()))));
            app.engine_ui.meta.album_meta.insert(ck, merged_album);
            pending.extend(apply_track_updates(app, bundle.tracks, &saved));
            (pending, bundle.credits)
        }
        EnrichEvent::Tracks(tracks, saved) => (apply_track_updates(app, tracks, &saved), Vec::new()),
        EnrichEvent::Artist(meta) => {
            let w: PendingWrite = Box::pin(app.writes.write(StoreWrite::ArtistMetadata(meta.clone())));
            app.engine_ui.meta.artist_meta.insert(meta.artist_key.clone(), meta);
            (vec![w], Vec::new())
        }
    };
    app.invalidate_each(Dirty::meta(), cx);
    out
}

fn apply_track_updates(app: &mut OrbisApp, tracks: Vec<TrackMetadata>, saved: &HashMap<String, TrackMetadata>) -> Vec<PendingWrite> {
    let mut pending: Vec<PendingWrite> = Vec::with_capacity(tracks.len());
    for tm in tracks {
        let old = saved.get(&tm.track_id).cloned();
        let mut merged = merge_track_rerun(tm, old.as_ref());
        keep_known_lyrics(&mut merged, old.as_ref());
        preserve_ai_track(&mut merged, old.as_ref());
        pending.push(Box::pin(app.writes.write(StoreWrite::TrackMetadata(merged.clone()))));
        let id = merged.track_id.clone();
        app.engine_ui.meta.insert_track_meta(merged);
        app.engine_ui.meta.refresh_parsed_lyrics(&id);
    }
    pending
}

async fn run_worker_pool(
    job_rx: async_channel::Receiver<EnrichJob>,
    ev_tx: async_channel::Sender<EnrichEvent>,
    queries: QueryHandle,
    acoustid_key: Arc<Option<String>>,
    media_dir: std::path::PathBuf,
) {
    job_rx
        .for_each_concurrent(ENRICH_CONCURRENCY, |job| {
            let (ev_tx, queries, acoustid_key, media_dir) = (ev_tx.clone(), queries.clone(), Arc::clone(&acoustid_key), media_dir.clone());
            async move {
                if let Some(ev) = run_job(job, queries, acoustid_key, media_dir).await {
                    let _ = ev_tx.send(ev).await;
                }
            }
        })
        .await;
}

/// The profiles the catalog holds for `tracks`: what an update merges into, and which ones already have lyrics.
async fn saved_profiles(queries: &QueryHandle, tracks: &[Track]) -> HashMap<String, TrackMetadata> {
    let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    queries.ask(|r| QueryRequest::TrackMeta(ids, r)).await.unwrap_or_default()
}

/// Tracks whose saved profile already has lyrics are not looked up again.
fn needing_lyrics(tracks: Vec<Track>, saved: &HashMap<String, TrackMetadata>) -> Vec<Track> {
    tracks.into_iter().filter(|t| !saved.get(&t.id).is_some_and(TrackMetadata::has_lyrics)).collect()
}

async fn local_lyrics_map(queries: &QueryHandle, tracks: &[Track]) -> HashMap<String, (String, String)> {
    join_all(tracks.iter().map(|t| async move { queries.ask(|r| QueryRequest::LocalLyrics(t.audio_path.clone(), r)).await.map(|l| (t.id.clone(), l)) }))
        .await
        .into_iter()
        .flatten()
        .collect()
}

async fn run_job(job: EnrichJob, queries: QueryHandle, acoustid_key: Arc<Option<String>>, media_dir: std::path::PathBuf) -> Option<EnrichEvent> {
    match job {
        EnrichJob::Album { cluster_key, tracks, tracks_needing_meta, pinned } => {
            let saved = saved_profiles(&queries, &tracks_needing_meta).await;
            let tracks_needing_meta = needing_lyrics(tracks_needing_meta, &saved);
            let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
            let facts = queries.ask(|r| QueryRequest::TagFacts(ids.clone(), r)).await.unwrap_or_default();
            let year = queries.ask(|r| QueryRequest::MostCommonYear(ids, r)).await;
            let local_lyrics = local_lyrics_map(&queries, &tracks_needing_meta).await;
            let ident = AlbumIdentity { facts, pinned, acoustid_key: (*acoustid_key).clone(), year };
            let mut bundle = enrich_album_online(&cluster_key, &tracks, &tracks_needing_meta, &local_lyrics, &media_dir, &ident).await.ok()??;
            with_measured(&queries, &mut bundle.tracks).await;
            Some(EnrichEvent::AlbumBundle(bundle, saved))
        }
        EnrichJob::AlbumLyrics { album, tracks_needing_meta } => {
            let saved = saved_profiles(&queries, &tracks_needing_meta).await;
            let tracks_needing_meta = needing_lyrics(tracks_needing_meta, &saved);
            if tracks_needing_meta.is_empty() {
                return None;
            }
            let local_lyrics = local_lyrics_map(&queries, &tracks_needing_meta).await;
            let mut updated = enrich_missing_tracks_lyrics(&album, &tracks_needing_meta, &local_lyrics).await;
            if updated.is_empty() {
                return None;
            }
            with_measured(&queries, &mut updated).await;
            Some(EnrichEvent::Tracks(updated, saved))
        }
        EnrichJob::Artist { artist_key, name, genres } => enrich_artist_online(&artist_key, &name, &genres, &media_dir).await.map(EnrichEvent::Artist),
    }
}

#[cfg(test)]
#[path = "auto_enrich_tests.rs"]
mod tests;
