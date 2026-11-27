use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_db::OrbisStore;
use orbis_library::read_local_lyrics;
use orbis_mcp::metadata_gen::{generate_album_metadata, generate_track_metadata};
use orbis_types::{AlbumMetadata, OrbisCommand, OrbisResponse, TagPatch, Track, TrackMetadata};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct MetadataUiState {
    pub album_meta: HashMap<String, AlbumMetadata>,
    pub track_meta: HashMap<String, TrackMetadata>,
    pub local_lyrics: HashMap<String, Option<(String, String)>>,
    pub busy_albums: HashSet<String>,
    pub busy_tracks: HashSet<String>,
}

impl MetadataUiState {
    pub fn load_from_store(store: &OrbisStore) -> Self {
        Self {
            album_meta: store.load_all_album_metadata(),
            track_meta: store.load_all_track_metadata(),
            local_lyrics: HashMap::new(),
            busy_albums: HashSet::new(),
            busy_tracks: HashSet::new(),
        }
    }
}

impl OrbisApp {
    pub fn open_track_metadata(&mut self, track_id: &str) {
        self.probe_local_lyrics(track_id);
        self.modal = Some(ModalKind::TrackMetadata(track_id.to_string()));
    }

    pub fn probe_local_lyrics(&mut self, track_id: &str) {
        if self.engine_ui.meta.local_lyrics.contains_key(track_id) {
            return;
        }
        let path = self.track_by_id(track_id).map(|t| t.audio_path.clone());
        let found = path.as_deref().and_then(read_local_lyrics);
        self.engine_ui.meta.local_lyrics.insert(track_id.to_string(), found);
    }

    pub fn track_lyrics(&self, track_id: &str) -> Option<(String, String)> {
        if let Some(m) = self.engine_ui.meta.track_meta.get(track_id)
            && let Some(ref lrc) = m.lyrics_lrc
            && !lrc.trim().is_empty()
        {
            let src = m.lyrics_source.clone().unwrap_or_else(|| "AI Lyrics".into());
            return Some((lrc.clone(), src));
        }
        self.engine_ui.meta.local_lyrics.get(track_id).and_then(Clone::clone)
    }

    pub fn track_has_lyrics(&self, track_id: &str) -> bool {
        self.track_lyrics(track_id).is_some()
    }

    pub fn current_track_has_lyrics(&self) -> bool {
        self.current_track().is_some_and(|t| self.track_has_lyrics(&t.id))
    }

    pub fn toggle_karaoke(&mut self) {
        if self.karaoke_open {
            self.karaoke_open = false;
            return;
        }
        if let Some(id) = self.current_track().map(|t| t.id.clone()) {
            self.probe_local_lyrics(&id);
        }
        self.close_modal();
        self.close_avatar_menu();
        self.close_output_picker();
        self.karaoke_open = true;
    }

    pub fn generate_album_metadata_ai(&mut self, cluster_key: String, cx: &mut Context<Self>) {
        if self.engine_ui.meta.busy_albums.contains(&cluster_key) {
            return;
        }
        let album_tracks: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| t.cluster_key() == cluster_key)
            .cloned()
            .collect();
        if album_tracks.is_empty() {
            return;
        }
        let album_name = album_tracks[0].album.clone();
        self.engine_ui.meta.busy_albums.insert(cluster_key.clone());
        let toast_id = self.toast_loading(format!("Generating AI metadata for \"{album_name}\"..."));

        let cfg = self.session.ai.clone();
        let clis = self.ai_ui.clis.clone();
        let ck_bg = cluster_key.clone();
        let (tx, rx) = async_channel::bounded::<(Result<AlbumMetadata, String>, Vec<TrackMetadata>)>(1);

        let task = async move {
            let alb_res = generate_album_metadata(&cfg, &clis, &ck_bg, &album_tracks).await;
            let mut enriched_tracks = Vec::new();
            for tr in album_tracks.iter().take(8) {
                let local = read_local_lyrics(&tr.audio_path);
                if let Ok(tm) = generate_track_metadata(&cfg, &clis, tr, local).await {
                    enriched_tracks.push(tm);
                }
            }
            let _ = tx.send((alb_res, enriched_tracks)).await;
        };

        if let Some(rt) = self.remote_bridge.tokio_host() {
            rt.spawn(task);
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = orbis_control::TokioRuntimeHost::start() {
                    rt.block_on(task);
                }
            });
        }

        cx.spawn(async move |this, cx| {
            if let Ok((alb_res, track_metas)) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.engine_ui.meta.busy_albums.remove(&cluster_key);
                    let mut lyric_hits = 0_usize;
                    for tm in track_metas {
                        if tm.has_lyrics() { lyric_hits += 1; }
                        let _ = app.store.save_track_metadata(&tm);
                        app.engine_ui.meta.track_meta.insert(tm.track_id.clone(), tm);
                    }
                    match alb_res {
                        Ok(meta) => {
                            let by = meta.generated_by.clone();
                            let _ = app.store.save_album_metadata(&meta);
                            app.engine_ui.meta.album_meta.insert(cluster_key.clone(), meta);
                            let note = if lyric_hits > 0 {
                                format!("Album metadata ready via {by} ({lyric_hits} track lyrics synced)")
                            } else {
                                format!("Album metadata ready via {by}")
                            };
                            app.resolve_toast(toast_id, crate::toast::ToastKind::Success, note);
                        }
                        Err(err) => {
                            app.resolve_toast(toast_id, crate::toast::ToastKind::Error, err);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn generate_track_metadata_ai(&mut self, track_id: String, open_modal: bool, cx: &mut Context<Self>) {
        if open_modal {
            self.open_track_metadata(&track_id);
        }
        if self.engine_ui.meta.busy_tracks.contains(&track_id) {
            return;
        }
        let Some(track) = self.track_by_id(&track_id).cloned() else {
            return;
        };
        let title = track.title.clone();
        self.engine_ui.meta.busy_tracks.insert(track_id.clone());
        let toast_id = self.toast_loading(format!("Generating metadata & lyrics for \"{title}\"..."));

        let cfg = self.session.ai.clone();
        let clis = self.ai_ui.clis.clone();
        let (tx, rx) = async_channel::bounded::<Result<TrackMetadata, String>>(1);

        let task = async move {
            let local = read_local_lyrics(&track.audio_path);
            let res = generate_track_metadata(&cfg, &clis, &track, local).await;
            let _ = tx.send(res).await;
        };

        if let Some(rt) = self.remote_bridge.tokio_host() {
            rt.spawn(task);
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = orbis_control::TokioRuntimeHost::start() {
                    rt.block_on(task);
                }
            });
        }

        cx.spawn(async move |this, cx| {
            if let Ok(res) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.engine_ui.meta.busy_tracks.remove(&track_id);
                    match res {
                        Ok(meta) => {
                            let has_lrc = meta.has_lyrics();
                            let src = meta.lyrics_source.clone().unwrap_or_default();
                            let by = meta.generated_by.clone();
                            let _ = app.store.save_track_metadata(&meta);
                            app.engine_ui.meta.track_meta.insert(track_id.clone(), meta);
                            let msg = if has_lrc {
                                format!("Metadata & lyrics ({src}) ready via {by}")
                            } else {
                                format!("Track metadata ready via {by}")
                            };
                            app.resolve_toast(toast_id, crate::toast::ToastKind::Success, msg);
                        }
                        Err(err) => {
                            app.resolve_toast(toast_id, crate::toast::ToastKind::Error, err);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn apply_track_metadata_tags(&mut self, track_id: &str) {
        let Some(meta) = self.engine_ui.meta.track_meta.get(track_id).cloned() else { return };
        let Some(orig) = self.track_by_id(track_id).cloned() else { return };
        let next_genre = meta.genre.as_deref().map(str::trim).filter(|g| !g.is_empty() && *g != orig.genre);
        let Some(genre) = next_genre else {
            self.notify_toast("Track tags are already up to date");
            return;
        };
        let patch = TagPatch {
            track_id: orig.id.clone(),
            title: None,
            artist: None,
            album: None,
            genre: Some(genre.to_string()),
        };
        match self.audio.send(OrbisCommand::StageTagEdits { patches: vec![patch], dry_run: false }) {
            OrbisResponse::TagPreview { applied: true, .. } => {
                if let Some(&idx) = self.track_index.get(track_id)
                    && let Some(tr) = self.tracks.get_mut(idx)
                {
                    tr.genre = genre.to_string();
                    let _ = self.store.save_user_tracks(&[tr.clone()]);
                }
                self.tracks_view.invalidate_cache();
                self.toast_success(format!("Applied genre tag \"{genre}\""));
            }
            OrbisResponse::Error { message, .. } => self.toast_error(message),
            _ => {}
        }
    }
}
