use super::merge::{enriched_album, enriched_track};
use super::{lyrics_of, saved_album, with_measured};
use crate::region_views::Dirty;
use crate::state::{ActiveNav, OrbisApp, SettingsTab};
use futures_util::FutureExt;
use futures_util::future::{Either, select};
use gpui::Context;
use orbis_mcp::metadata_gen::{AlbumIdentity, AlbumMetadataBundle, enrich_album_online, enrich_artist_online, enrich_missing_tracks_lyrics};
use orbis_types::catalog_keys::artist_key;
use orbis_types::enrich::{EnrichJob, EnrichKind, EnrichOutcome};
use orbis_types::{AlbumMetadata, ArtistMetadata, Credit, OrbisCommand, QueryHandle, QueryRequest, StoreWrite, Track, TrackMetadata};
use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::pin::pin;
use std::time::{Duration, Instant};

/// Lookups in flight at once: the catalogs' own request rates are the limit, so more would only queue.
const WORKERS: usize = 4;
/// How often an idle worker looks for new or retryable jobs.
const POLL: Duration = Duration::from_secs(5);
/// A thin artist profile (some of its requests failed) is saved only after this many retries.
const ARTIST_RETRIES: u32 = 3;
/// Saved credits show in the classical pages at most this often: reading that graph is work for the whole library.
const GRAPH_EVERY: Duration = Duration::from_secs(60);

/// What a lookup found, with the saved profiles it merges into.
enum Found {
    Album(Box<(AlbumMetadataBundle, Option<AlbumMetadata>)>, HashMap<String, TrackMetadata>),
    Tracks(Vec<TrackMetadata>, HashMap<String, TrackMetadata>),
    Artist(Box<ArtistMetadata>),
}

type Answer = (Option<Found>, EnrichOutcome);
/// A job, `MetadataUiState::epoch` when it started, and its answer.
type Finished = (EnrichJob, u32, Answer);

/// What becomes of an answer; `failed` when one of its requests was not answered.
fn judge(answer: Answer, failed: bool, tries: u32) -> Answer {
    match (answer, failed) {
        ((Some(Found::Artist(_)), _), true) if tries < ARTIST_RETRIES => (None, EnrichOutcome::Failed),
        ((Some(Found::Artist(a)), _), _) => (Some(Found::Artist(a)), EnrichOutcome::Done),
        ((Some(found), _), true) => (Some(found), EnrichOutcome::Failed),
        ((None, EnrichOutcome::NoMatch), true) => (None, EnrichOutcome::Failed),
        (answer, _) => answer,
    }
}

/// How long to rest once `failures` lookups in a row failed: offline, every other one would fail too.
fn rest_after(failures: u32) -> Duration {
    Duration::from_secs(5 * 2_u64.pow(failures.saturating_sub(1).min(7))).min(Duration::from_secs(600))
}

impl OrbisApp {
    /// Works through the catalog's metadata queue for as long as the app runs.
    pub(crate) fn run_enrichment(&self, cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        let (tx, rx) = async_channel::bounded::<Finished>(WORKERS);
        cx.spawn(async move |this, cx| {
            let mut running: Vec<EnrichJob> = Vec::new();
            let (mut failures, mut rest_until) = (0_u32, None::<Instant>);
            let (mut graph_stale, mut graph_read, mut counted) = (false, None::<Instant>, None::<Instant>);
            loop {
                let Ok((first, shown)) = this.update(cx, |app, _| (app.wanted_first(), app.shows_enrich_counts())) else { return };
                if let Some(first) = first
                    && running.len() < WORKERS
                    && rest_until.is_none_or(|t| Instant::now() >= t)
                {
                    // Those running are still queued: ask for enough to get past them.
                    let jobs = queries.ask(|r| QueryRequest::EnrichJobs(first, WORKERS * 2, r)).await.unwrap_or_default();
                    for job in jobs {
                        if running.len() < WORKERS && !running.iter().any(|j| j.kind == job.kind && j.id == job.id) {
                            running.push(job.clone());
                            let _ = this.update(cx, |app, _| app.start_lookup(job, tx.clone()));
                        }
                    }
                }
                // Counting reads the whole queue: not after every job.
                if shown
                    && counted.is_none_or(|t| t.elapsed() >= POLL)
                    && let Some(counts) = queries.ask(QueryRequest::EnrichCounts).await
                {
                    counted = Some(Instant::now());
                    let _ = this.update(cx, |app, cx| {
                        if app.engine_ui.meta.enrich_counts.replace(counts) != Some(counts) {
                            app.invalidate(Dirty::settings_page(), cx);
                        }
                    });
                }
                if graph_stale && (running.is_empty() || graph_read.is_none_or(|t| t.elapsed() >= GRAPH_EVERY)) {
                    (graph_stale, graph_read) = (false, Some(Instant::now()));
                    let _ = this.update(cx, |app, _| app.reload_classical_graph());
                }
                let Either::Left((Ok((job, epoch, (found, mut outcome))), _)) = select(pin!(rx.recv()), pin!(cx.background_executor().timer(POLL))).await
                else {
                    continue;
                };
                running.retain(|j| j.kind != job.kind || j.id != job.id);
                let found_nothing = found.as_ref().is_none_or(|f| matches!(f, Found::Tracks(t, _) if t.is_empty()));
                if let Some(found) = found.filter(|_| !found_nothing) {
                    let Ok(applied) = this.update(cx, |app, cx| app.apply_found(found, epoch, cx)) else { return };
                    let (writes, credits) = applied.unwrap_or_else(|superseded| {
                        outcome = superseded;
                        Default::default()
                    });
                    // One at a time: a box set's tracks would overflow the writer's queue.
                    for w in writes {
                        let Ok(written) = this.update(cx, |app, _| app.writes.write(w)) else { return };
                        if written.await.is_err() {
                            outcome = EnrichOutcome::Failed;
                        }
                    }
                    let core = this.update(cx, |app, _| (!app.audio.is_remote()).then(|| app.audio.handle())).ok().flatten();
                    if !credits.is_empty()
                        && let Some(core) = core
                    {
                        let _ = core.send(OrbisCommand::SaveTrackCredits { credits }).await;
                        graph_stale = true;
                    }
                }
                // One catalog being down must not slow the lookups that the others answer.
                failures = if outcome == EnrichOutcome::Failed && found_nothing { failures.saturating_add(1) } else { 0 };
                rest_until = (failures > 0).then(|| Instant::now() + rest_after(failures));
                let Ok(settled) = this.update(cx, |app, _| app.writes.write(StoreWrite::EnrichSettled(job, outcome))) else { return };
                if settled.await.is_err() {
                    // The job is still queued as it was: do not spin on a catalog that cannot be written.
                    rest_until = Some(Instant::now() + rest_after(u32::MAX));
                }
            }
        })
        .detach();
    }

    /// What to look up before the rest: the playing track and the open page. `None` while the owner paused lookups
    /// or a backup or restore runs.
    fn wanted_first(&self) -> Option<Vec<(EnrichKind, String)>> {
        if !self.session.auto_enrich_on_scan || self.backup_ui.busy {
            return None;
        }
        let mut first = Vec::new();
        if let Some(t) = self.current_track() {
            first.extend([(EnrichKind::Album, t.cluster_key()), (EnrichKind::Artist, artist_key(&t.artist))]);
        }
        first.extend(self.selected_album.clone().map(|k| (EnrichKind::Album, k)));
        first.extend(self.artists_view.selected_artist.clone().map(|k| (EnrichKind::Artist, k)));
        Some(first)
    }

    fn shows_enrich_counts(&self) -> bool {
        self.nav == ActiveNav::Settings && self.settings_tab == SettingsTab::Library
    }

    fn start_lookup(&self, job: EnrichJob, tx: async_channel::Sender<Finished>) {
        let (queries, busy, epoch) = (self.queries.clone(), self.engine_ui.meta.busy_tracks.clone(), self.engine_ui.meta.epoch);
        self.remote_bridge.spawn_bg(async move {
            let lookup = orbis_mcp::metadata_online::in_background(look_up(&job, &busy, &queries));
            // A panic must not keep this job's place for good.
            let answer = match AssertUnwindSafe(lookup).catch_unwind().await {
                Ok((answer, failed)) => judge(answer, failed, job.tries),
                Err(_) => (None, EnrichOutcome::Failed),
            };
            let _ = tx.send((job, epoch, answer)).await;
        });
    }

    fn reload_classical_graph(&mut self) {
        let queries = self.queries.clone();
        self.audio.when(async move { queries.ask(QueryRequest::ClassicalGraph).await }, |app, graph, cx| {
            if let Some(graph) = graph {
                // Sized by the library: freeing the old one takes too long for a frame.
                let old = std::mem::replace(&mut app.classical_graph, graph);
                cx.background_executor().spawn(async move { drop(old) }).detach();
                app.invalidate_each(Dirty::meta(), cx);
            }
        });
        self.engine_ui.ipc_cache.borrow_mut().clear();
        // Composers / Compositions caches key on tracks_rev.
        self.tracks_rev = self.tracks_rev.wrapping_add(1);
    }

    /// Shows what a lookup found; the merged profiles and the credits are the caller's to save. `Err` with how to settle
    /// the job when the user changed the same profile, or restored a backup, meanwhile: theirs stays.
    fn apply_found(&mut self, found: Found, epoch: u32, cx: &mut Context<'_, Self>) -> Result<(Vec<StoreWrite>, Vec<Credit>), EnrichOutcome> {
        if epoch != self.engine_ui.meta.epoch {
            return Err(EnrichOutcome::Failed);
        }
        let out = match found {
            Found::Album(found, saved_tracks) => {
                let (bundle, saved) = *found;
                let key = bundle.album.cluster_key.clone();
                let shown = self.engine_ui.meta.albums.get(&key);
                let asked_pin = saved.as_ref().and_then(|a| a.pinned_release.as_ref());
                if shown.is_some_and(|a| a.pinned_release.as_ref() != asked_pin) {
                    return Err(EnrichOutcome::Failed);
                }
                let merged = enriched_album(bundle.album, shown.or(saved.as_ref()));
                let mut writes = vec![StoreWrite::AlbumMetadata(merged.clone())];
                self.engine_ui.meta.albums.insert(key, merged);
                writes.extend(self.apply_tracks(bundle.tracks, &saved_tracks));
                (writes, bundle.credits)
            }
            Found::Tracks(tracks, saved) => (self.apply_tracks(tracks, &saved), Vec::new()),
            Found::Artist(meta) => {
                if self.engine_ui.meta.artists.get(&meta.artist_key).is_some() {
                    return Err(EnrichOutcome::Done);
                }
                self.engine_ui.meta.artists.insert(meta.artist_key.clone(), (*meta).clone());
                (vec![StoreWrite::ArtistMetadata(*meta)], Vec::new())
            }
        };
        self.invalidate_each(Dirty::meta(), cx);
        Ok(out)
    }

    fn apply_tracks(&mut self, tracks: Vec<TrackMetadata>, saved: &HashMap<String, TrackMetadata>) -> Vec<StoreWrite> {
        let mut writes = Vec::with_capacity(tracks.len());
        for tm in tracks {
            let old = self.engine_ui.meta.track_meta(&tm.track_id).or_else(|| saved.get(&tm.track_id));
            let merged = enriched_track(tm, old);
            writes.push(StoreWrite::TrackMetadata(merged.clone()));
            let id = merged.track_id.clone();
            self.engine_ui.meta.insert_track_meta(merged);
            self.engine_ui.meta.refresh_parsed_lyrics(&id);
        }
        writes
    }
}

/// Runs one job against the catalogs; tracks in `busy` are left to the run the user started.
async fn look_up(job: &EnrichJob, busy: &HashSet<String>, queries: &QueryHandle) -> Answer {
    let media_dir = orbis_types::app_support_dir();
    match job.kind {
        EnrichKind::Album => look_up_album(job, busy, queries, &media_dir).await,
        EnrichKind::Artist => {
            let saved = queries.ask(|r| QueryRequest::ArtistMeta(vec![job.id.clone()], r)).await;
            if saved.is_some_and(|m| !m.is_empty()) {
                return (None, EnrichOutcome::Done);
            }
            let genres: Vec<String> = Some(job.genre.clone()).filter(|g| !g.is_empty()).into_iter().collect();
            match enrich_artist_online(&job.id, &job.name, &genres, &media_dir).await {
                Some(m) => (Some(Found::Artist(Box::new(m))), EnrichOutcome::Done),
                None => (None, EnrichOutcome::NoMatch),
            }
        }
    }
}

/// What an album job still has to ask for.
#[derive(Debug, PartialEq, Eq)]
enum Ask {
    Nothing,
    /// The album is identified, or the track has none to identify.
    Lyrics,
    Catalogs,
}

/// `retry`: the last lookup was cut short, so what it saved may lack credits or a cover.
fn what_to_ask(lead: &Track, saved: Option<&AlbumMetadata>, needs_lyrics: bool, retry: bool) -> Ask {
    let identified = !retry && saved.is_some_and(|a| a.online_source.is_some());
    let pinned = saved.is_some_and(|a| a.pinned_release.is_some());
    match (identified || !(pinned || lead.has_album()), needs_lyrics) {
        (false, _) => Ask::Catalogs,
        (true, true) => Ask::Lyrics,
        (true, false) => Ask::Nothing,
    }
}

/// Settled for good only when `identified` and no track is left with untimed lyrics: someone may time those later.
fn lyrics_outcome(identified: bool, found: &[TrackMetadata]) -> EnrichOutcome {
    let untimed = found.iter().any(|t| t.has_lyrics() && !t.has_timed_lyrics());
    if identified && !untimed { EnrichOutcome::Done } else { EnrichOutcome::NoMatch }
}

async fn look_up_album(job: &EnrichJob, busy: &HashSet<String>, queries: &QueryHandle, media_dir: &Path) -> Answer {
    let cluster_key = job.id.as_str();
    let Some(tracks) = queries.ask(|r| QueryRequest::EnrichTracks(cluster_key.to_string(), r)).await else { return (None, EnrichOutcome::Failed) };
    let Some(lead) = tracks.first() else { return (None, EnrichOutcome::Gone) };
    let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    let saved = saved_album(queries, cluster_key).await;
    let saved_tracks = queries.ask(|r| QueryRequest::TrackMeta(ids.clone(), r)).await.unwrap_or_default();
    let without_lyrics: Vec<Track> =
        tracks.iter().filter(|t| !busy.contains(&t.id) && saved_tracks.get(&t.id).is_none_or(TrackMetadata::wants_lyrics)).cloned().collect();
    let ask = what_to_ask(lead, saved.as_ref(), !without_lyrics.is_empty(), job.tries > 0);
    if ask == Ask::Nothing {
        return (None, EnrichOutcome::Done);
    }
    let local_lyrics = lyrics_of(queries, &without_lyrics).await;
    if ask == Ask::Lyrics {
        let identified = saved.is_some();
        let album = saved.unwrap_or_else(|| AlbumMetadata {
            cluster_key: cluster_key.to_string(),
            album_title: lead.album.clone(),
            artist: lead.artist.clone(),
            ..Default::default()
        });
        let mut found = enrich_missing_tracks_lyrics(&album, &without_lyrics, &local_lyrics).await;
        let outcome = lyrics_outcome(identified || !found.is_empty(), &found);
        with_measured(queries, &mut found).await;
        return (Some(Found::Tracks(found, saved_tracks)), outcome);
    }
    let facts = queries.ask(|r| QueryRequest::TagFacts(ids.clone(), r)).await.unwrap_or_default();
    let year = queries.ask(|r| QueryRequest::MostCommonYear(ids, r)).await;
    let pinned = saved.as_ref().and_then(|a| a.pinned_release.clone());
    let ident = AlbumIdentity { facts, pinned, acoustid_keys: orbis_mcp::keychain::acoustid_keys(), year };
    match enrich_album_online(cluster_key, &tracks, &without_lyrics, &local_lyrics, media_dir, &ident).await {
        Ok(Some(mut bundle)) => {
            let outcome = lyrics_outcome(bundle.album.online_source.is_some(), &bundle.tracks);
            with_measured(queries, &mut bundle.tracks).await;
            (Some(Found::Album(Box::new((bundle, saved)), saved_tracks)), outcome)
        }
        // `Err`: the pinned release is gone from its catalog.
        Ok(None) | Err(_) => (None, EnrichOutcome::NoMatch),
    }
}

#[cfg(test)]
#[path = "auto_enrich_tests.rs"]
mod tests;
