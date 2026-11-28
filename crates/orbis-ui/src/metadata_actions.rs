use crate::state::{ModalKind, OrbisApp};
use crate::toast::ToastKind;
use gpui::Context;
use orbis_db::OrbisStore;
use orbis_library::read_local_lyrics;
use orbis_mcp::metadata_gen::{ArtistContext, generate_album_bundle, generate_artist_metadata, generate_track_metadata};
use orbis_types::{
    AlbumMetadata, ArtistMetadata, OrbisCommand, OrbisResponse, ParsedLyrics, TagPatch, Track, TrackMetadata,
    parse_lrc,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Default)]
pub struct MetadataUiState {
    pub album_meta: HashMap<String, AlbumMetadata>,
    pub track_meta: HashMap<String, TrackMetadata>,
    pub artist_meta: HashMap<String, ArtistMetadata>,
    pub busy_artists: HashSet<String>,
    pub local_lyrics: HashMap<String, Option<(String, String)>>,
    pub parsed_lyrics: HashMap<String, (String, Arc<ParsedLyrics>)>,
    pub probing_lyrics: HashSet<String>,
    pub busy_albums: HashSet<String>,
    pub busy_tracks: HashSet<String>,
}

impl MetadataUiState {
    pub fn load_from_store(store: &OrbisStore) -> Self {
        let track_meta = store.load_all_track_metadata();
        let mut parsed_lyrics = HashMap::new();
        for (id, tm) in &track_meta {
            if let Some(ref raw) = tm.lyrics_lrc && !raw.trim().is_empty() {
                let src = tm.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into());
                parsed_lyrics.insert(id.clone(), (src, Arc::new(parse_lrc(raw))));
            }
        }
        Self {
            album_meta: store.load_all_album_metadata(),
            artist_meta: store.load_all_artist_metadata(),
            track_meta,
            parsed_lyrics,
            ..Default::default()
        }
    }

    pub fn refresh_parsed_lyrics(&mut self, track_id: &str) {
        let found = self.track_meta.get(track_id)
            .and_then(|m| m.lyrics_lrc.as_deref().filter(|s| !s.trim().is_empty()).map(|r| (r.to_string(), m.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into()))))
            .or_else(|| self.local_lyrics.get(track_id).and_then(Clone::clone));
        match found {
            Some((raw, src)) => { self.parsed_lyrics.insert(track_id.to_string(), (src, Arc::new(parse_lrc(&raw)))); }
            None => { self.parsed_lyrics.remove(track_id); }
        }
    }
}

/// In-app overlay of verified online data: canonical titles and downloaded covers replace what the
/// files say, without touching the files (re-applied on every launch, since a rescan restores file tags).
/// Covers only fill tracks that have none of their own. Returns whether anything changed.
pub(crate) fn apply_online_overlay(
    tracks: &mut [Track],
    albums: &HashMap<String, AlbumMetadata>,
    track_meta: &HashMap<String, TrackMetadata>,
) -> bool {
    let mut changed = false;
    for tr in tracks.iter_mut() {
        let tm = track_meta.get(&tr.id);
        let album = albums.get(&tr.cluster_key());
        let title = tm.and_then(|m| m.canonical_title.as_deref())
            .or_else(|| album.and_then(|a| a.online_tracks.iter().find(|o| o.track_id == tr.id)).map(|o| o.title.as_str()))
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if let Some(t) = title && tr.title != t {
            tr.title = t.to_string();
            changed = true;
        }
        if tr.cover_path.as_ref().is_none_or(|p| !p.exists()) {
            let cover = tm.and_then(|m| m.cover_path.as_deref())
                .into_iter()
                .chain(album.and_then(|a| a.cover_path.as_deref()))
                .map(std::path::PathBuf::from)
                .find(|p| p.is_file());
            if let Some(c) = cover {
                tr.cover_path = Some(c);
                changed = true;
            }
        }
    }
    changed
}

impl OrbisApp {
    /// Re-applies the overlay after new metadata arrives and refreshes every view that caches tracks.
    fn refresh_online_overlay(&mut self) {
        if apply_online_overlay(&mut self.tracks, &self.engine_ui.meta.album_meta, &self.engine_ui.meta.track_meta) {
            self.tracks_rev = self.tracks_rev.wrapping_add(1);
            self.tracks_view.invalidate_cache();
        }
    }
}

/// Library facts handed to the artist dossier generator (owned, so they can cross into the background task).
pub struct ArtistGenRequest {
    pub key: String,
    pub name: String,
    pub genres: Vec<String>,
    pub albums: Vec<String>,
    pub track_titles: Vec<String>,
}

impl OrbisApp {
    pub fn generate_artist_metadata_ai(&mut self, req: ArtistGenRequest, cx: &mut Context<Self>) {
        if !self.engine_ui.meta.busy_artists.insert(req.key.clone()) { return; }
        let toast_id = self.toast_loading(format!("Building artist profile for \"{}\"... ", req.name));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let (tx, rx) = async_channel::bounded::<Result<ArtistMetadata, String>>(1);
        let key = req.key.clone();
        self.remote_bridge.spawn_bg(async move {
            let ctx = ArtistContext { artist_key: &req.key, name: &req.name, genres: &req.genres, albums: &req.albums, track_titles: &req.track_titles };
            let _ = tx.send(generate_artist_metadata(&cfg, &clis, &ctx, &OrbisStore::app_support_dir()).await).await;
        });
        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_artists.remove(&key);
                match outcome {
                    Ok(Ok(meta)) => {
                        let by = meta.generated_by.clone();
                        let saved = app.store.save_artist_metadata(&meta).is_ok();
                        app.engine_ui.meta.artist_meta.insert(key.clone(), meta);
                        if saved {
                            app.resolve_toast(toast_id, ToastKind::Success, format!("Artist profile ready via {by}"));
                        } else {
                            app.resolve_toast(toast_id, ToastKind::Error, "Built artist profile, but failed to save to SQLite");
                        }
                    }
                    Ok(Err(err)) => app.resolve_toast(toast_id, ToastKind::Error, err),
                    Err(_) => app.resolve_toast(toast_id, ToastKind::Error, "Background metadata worker stopped unexpectedly"),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

enum AlbumGenEvent { Album(Result<AlbumMetadata, String>), Track(TrackMetadata) }

impl OrbisApp {
    pub fn open_track_metadata(&mut self, track_id: &str, cx: &mut Context<Self>) {
        self.probe_local_lyrics_async(track_id.to_string(), cx);
        self.modal = Some(ModalKind::TrackMetadata(track_id.to_string()));
    }

    /// Probes `.lrc` / embedded tag lyrics off the GPUI UI thread so slow external/NAS drives never stall frames.
    pub fn probe_local_lyrics_async(&mut self, track_id: String, cx: &mut Context<Self>) {
        if self.engine_ui.meta.local_lyrics.contains_key(&track_id) || !self.engine_ui.meta.probing_lyrics.insert(track_id.clone()) {
            return;
        }
        let Some(path) = self.track_by_id(&track_id).map(|t| t.audio_path.clone()) else {
            self.engine_ui.meta.probing_lyrics.remove(&track_id);
            self.engine_ui.meta.local_lyrics.insert(track_id, None);
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { read_local_lyrics(&path) }).await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.probing_lyrics.remove(&track_id);
                app.engine_ui.meta.local_lyrics.insert(track_id.clone(), found);
                app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn track_parsed_lyrics(&self, track_id: &str) -> Option<(&str, &ParsedLyrics)> {
        self.engine_ui.meta.parsed_lyrics.get(track_id).map(|(src, p)| (src.as_str(), p.as_ref()))
    }
    pub fn track_has_lyrics(&self, track_id: &str) -> bool { self.engine_ui.meta.parsed_lyrics.contains_key(track_id) }
    pub fn current_track_has_lyrics(&self) -> bool { self.current_track().is_some_and(|t| self.track_has_lyrics(&t.id)) }

    pub fn toggle_karaoke(&mut self, cx: &mut Context<Self>) {
        if self.karaoke_open { self.karaoke_open = false; return; }
        if let Some(id) = self.current_track().map(|t| t.id.clone()) { self.probe_local_lyrics_async(id, cx); }
        self.close_modal(); self.close_avatar_menu(); self.close_output_picker();
        self.karaoke_open = true;
    }

    pub fn generate_album_metadata_ai(&mut self, cluster_key: String, cx: &mut Context<Self>) {
        if !self.engine_ui.meta.busy_albums.insert(cluster_key.clone()) { return; }
        let album_tracks: Vec<Track> = self.tracks.iter().filter(|t| t.cluster_key() == cluster_key).cloned().collect();
        if album_tracks.is_empty() { self.engine_ui.meta.busy_albums.remove(&cluster_key); return; }
        let tracks_needing_meta: Vec<Track> = album_tracks.iter()
            .filter(|t| !self.engine_ui.meta.track_meta.contains_key(&t.id)).take(8).cloned().collect();
        let toast_id = self.toast_loading(format!("Generating AI metadata for \"{}\"... ", album_tracks[0].album));

        let (cfg, clis, ck_bg) = (self.session.ai.clone(), self.ai_ui.clis.clone(), cluster_key.clone());
        let (tx, rx) = async_channel::unbounded::<AlbumGenEvent>();
        self.remote_bridge.spawn_bg(async move {
            let local_map: HashMap<String, (String, String)> = tracks_needing_meta
                .iter()
                .filter_map(|t| read_local_lyrics(&t.audio_path).map(|l| (t.id.clone(), l)))
                .collect();
            match generate_album_bundle(&cfg, &clis, &ck_bg, &album_tracks, &tracks_needing_meta, &local_map, &OrbisStore::app_support_dir()).await {
                Ok(bundle) => {
                    let _ = tx.send(AlbumGenEvent::Album(Ok(bundle.album))).await;
                    for tm in bundle.tracks {
                        let _ = tx.send(AlbumGenEvent::Track(tm)).await;
                    }
                }
                Err(err) => {
                    let _ = tx.send(AlbumGenEvent::Album(Err(err))).await;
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
                            if app.store.save_album_metadata(&meta).is_err() { save_err = true; }
                            app.engine_ui.meta.album_meta.insert(cluster_key.clone(), meta);
                            album_ok = true;
                        }
                        AlbumGenEvent::Album(Err(e)) => album_err = Some(e),
                        AlbumGenEvent::Track(tm) => {
                            if tm.has_lyrics() { lyric_hits += 1; }
                            if app.store.save_track_metadata(&tm).is_err() { save_err = true; }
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
                app.refresh_online_overlay();
                if let Some(err) = album_err {
                    app.resolve_toast(toast_id, ToastKind::Error, err);
                } else if !album_ok {
                    app.resolve_toast(toast_id, ToastKind::Error, "Background metadata worker stopped unexpectedly");
                } else if save_err {
                    app.resolve_toast(toast_id, ToastKind::Error, "Generated metadata, but failed to save to SQLite");
                } else if lyric_hits > 0 {
                    app.resolve_toast(toast_id, ToastKind::Success, format!("Album metadata ready via {backend} ({lyric_hits} track lyrics synced)"));
                } else {
                    app.resolve_toast(toast_id, ToastKind::Success, format!("Album metadata ready via {backend}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn generate_track_metadata_ai(&mut self, track_id: String, open_modal: bool, cx: &mut Context<Self>) {
        if open_modal { self.open_track_metadata(&track_id, cx); }
        if !self.engine_ui.meta.busy_tracks.insert(track_id.clone()) { return; }
        let Some(track) = self.track_by_id(&track_id).cloned() else {
            self.engine_ui.meta.busy_tracks.remove(&track_id);
            return;
        };
        let toast_id = self.toast_loading(format!("Generating metadata & lyrics for \"{}\"... ", track.title));
        let (cfg, clis) = (self.session.ai.clone(), self.ai_ui.clis.clone());
        let (tx, rx) = async_channel::bounded::<Result<TrackMetadata, String>>(1);

        self.remote_bridge.spawn_bg(async move {
            let local = read_local_lyrics(&track.audio_path);
            let _ = tx.send(generate_track_metadata(&cfg, &clis, &track, local, &OrbisStore::app_support_dir()).await).await;
        });

        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.busy_tracks.remove(&track_id);
                match outcome {
                    Ok(Ok(meta)) => {
                        let (has_lrc, src, by) = (meta.has_lyrics(), meta.lyrics_source.clone().unwrap_or_default(), meta.generated_by.clone());
                        let saved = app.store.save_track_metadata(&meta).is_ok();
                        app.engine_ui.meta.track_meta.insert(track_id.clone(), meta);
                        app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                        app.refresh_online_overlay();
                        if !saved {
                            app.resolve_toast(toast_id, ToastKind::Error, "Generated metadata, but failed to save to SQLite");
                        } else if has_lrc {
                            app.resolve_toast(toast_id, ToastKind::Success, format!("Metadata & lyrics ({src}) ready via {by}"));
                        } else {
                            app.resolve_toast(toast_id, ToastKind::Success, format!("Track metadata ready via {by}"));
                        }
                    }
                    Ok(Err(err)) => app.resolve_toast(toast_id, ToastKind::Error, err),
                    Err(_) => app.resolve_toast(toast_id, ToastKind::Error, "Background metadata worker stopped unexpectedly"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_track_metadata_tags(&mut self, track_id: &str) {
        let Some(meta) = self.engine_ui.meta.track_meta.get(track_id).cloned() else { return };
        let Some(orig) = self.track_by_id(track_id).cloned() else { return };
        let Some(genre) = meta.genre.as_deref().map(str::trim).filter(|g| !g.is_empty() && *g != orig.genre) else {
            self.notify_toast("Track tags are already up to date");
            return;
        };
        let patch = TagPatch { track_id: orig.id.clone(), title: None, artist: None, album: None, genre: Some(genre.to_string()) };
        match self.audio.send(OrbisCommand::StageTagEdits { patches: vec![patch], dry_run: false }) {
            OrbisResponse::TagPreview { applied: true, .. } => {
                if let Some(&idx) = self.track_index.get(track_id) && let Some(tr) = self.tracks.get_mut(idx) {
                    tr.genre = genre.to_string();
                    if self.store.save_user_tracks(std::slice::from_ref(tr)).is_err() {
                        self.toast_error("Updated audio tag, but failed to persist track in SQLite");
                        return;
                    }
                }
                self.tracks_rev = self.tracks_rev.wrapping_add(1);
                self.tracks_view.invalidate_cache();
                self.toast_success(format!("Applied genre tag \"{genre}\""));
            }
            OrbisResponse::Error { message, .. } => self.toast_error(message),
            _ => {}
        }
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::apply_online_overlay;
    use orbis_types::{AlbumMetadata, OnlineTrackInfo, Track, TrackMetadata};
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn track(id: &str, title: &str, cover: Option<PathBuf>) -> Track {
        Track {
            id: id.into(), title: title.into(), album: "Kind of Blue".into(), artist: "Miles Davis".into(), genre: String::new(),
            duration: 1.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false,
            wave: vec![], cover_path: cover, audio_path: PathBuf::new(),
        }
    }

    #[test]
    fn overlay_sets_canonical_titles_and_fills_only_missing_covers() {
        let dir = std::env::temp_dir().join(format!("orbis-overlay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (online_cover, own_cover) = (dir.join("online.jpg"), dir.join("own.jpg"));
        std::fs::write(&online_cover, b"x").unwrap();
        std::fs::write(&own_cover, b"x").unwrap();

        let mut tracks = vec![track("a", "Track 01", None), track("b", "blue in green", Some(own_cover.clone())), track("c", "Flamenco", None)];
        let ck = tracks[0].cluster_key();
        let album = AlbumMetadata {
            cluster_key: ck.clone(),
            cover_path: Some(online_cover.to_string_lossy().into()),
            online_tracks: vec![OnlineTrackInfo { track_id: "a".into(), title: "So What".into(), ..Default::default() }],
            ..Default::default()
        };
        let tm = TrackMetadata { track_id: "b".into(), canonical_title: Some("Blue in Green".into()), ..Default::default() };
        let albums = HashMap::from([(ck, album)]);
        let metas = HashMap::from([("b".to_string(), tm)]);

        assert!(apply_online_overlay(&mut tracks, &albums, &metas));
        assert_eq!(tracks[0].title, "So What", "album tracklist gives the canonical title");
        assert_eq!(tracks[1].title, "Blue in Green", "track metadata gives the canonical title");
        assert_eq!(tracks[2].title, "Flamenco", "unmatched track keeps its own title");
        assert_eq!(tracks[0].cover_path.as_ref(), Some(&online_cover));
        assert_eq!(tracks[1].cover_path.as_ref(), Some(&own_cover), "never replaces the user's own cover");
        assert!(!apply_online_overlay(&mut tracks, &albums, &metas), "second pass changes nothing");
        let _ = std::fs::remove_dir_all(dir);
    }
}
