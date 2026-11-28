use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_db::OrbisStore;
use orbis_library::read_local_lyrics;
use orbis_types::{
    AlbumMetadata, OrbisCommand, OrbisResponse, ParsedLyrics, TagPatch, TrackMetadata, parse_lrc,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod ai_gen;

#[derive(Default)]
pub struct MetadataUiState {
    pub album_meta: HashMap<String, AlbumMetadata>,
    pub track_meta: HashMap<String, TrackMetadata>,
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
            if let Some(ref raw) = tm.lyrics_lrc
                && !raw.trim().is_empty()
            {
                let src = tm
                    .lyrics_source
                    .clone()
                    .unwrap_or_else(|| "AI Lyrics".into());
                parsed_lyrics.insert(id.clone(), (src, Arc::new(parse_lrc(raw))));
            }
        }
        Self {
            album_meta: store.load_all_album_metadata(),
            track_meta,
            parsed_lyrics,
            ..Default::default()
        }
    }

    pub fn refresh_parsed_lyrics(&mut self, track_id: &str) {
        let found = self
            .track_meta
            .get(track_id)
            .and_then(|m| {
                m.lyrics_lrc
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|r| {
                        (
                            r.to_string(),
                            m.lyrics_source
                                .clone()
                                .unwrap_or_else(|| "AI Lyrics".into()),
                        )
                    })
            })
            .or_else(|| self.local_lyrics.get(track_id).and_then(Clone::clone));
        match found {
            Some((raw, src)) => {
                self.parsed_lyrics
                    .insert(track_id.to_string(), (src, Arc::new(parse_lrc(&raw))));
            }
            None => {
                self.parsed_lyrics.remove(track_id);
            }
        }
    }
}

impl OrbisApp {
    pub fn open_track_metadata(&mut self, track_id: &str, cx: &mut Context<Self>) {
        self.probe_local_lyrics_async(track_id.to_string(), cx);
        self.modal = Some(ModalKind::TrackMetadata(track_id.to_string()));
    }

    /// Probes `.lrc` / embedded tag lyrics off the GPUI UI thread so slow external/NAS drives never stall frames.
    pub fn probe_local_lyrics_async(&mut self, track_id: String, cx: &mut Context<Self>) {
        if self.engine_ui.meta.local_lyrics.contains_key(&track_id)
            || !self.engine_ui.meta.probing_lyrics.insert(track_id.clone())
        {
            return;
        }
        let Some(path) = self.track_by_id(&track_id).map(|t| t.audio_path.clone()) else {
            self.engine_ui.meta.probing_lyrics.remove(&track_id);
            self.engine_ui.meta.local_lyrics.insert(track_id, None);
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { read_local_lyrics(&path) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.meta.probing_lyrics.remove(&track_id);
                app.engine_ui
                    .meta
                    .local_lyrics
                    .insert(track_id.clone(), found);
                app.engine_ui.meta.refresh_parsed_lyrics(&track_id);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn track_parsed_lyrics(&self, track_id: &str) -> Option<(&str, &ParsedLyrics)> {
        self.engine_ui
            .meta
            .parsed_lyrics
            .get(track_id)
            .map(|(src, p)| (src.as_str(), p.as_ref()))
    }
    pub fn track_has_lyrics(&self, track_id: &str) -> bool {
        self.engine_ui.meta.parsed_lyrics.contains_key(track_id)
    }
    pub fn current_track_has_lyrics(&self) -> bool {
        self.current_track()
            .is_some_and(|t| self.track_has_lyrics(&t.id))
    }

    pub fn toggle_karaoke(&mut self, cx: &mut Context<Self>) {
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
    }
    pub fn apply_track_metadata_tags(&mut self, track_id: &str) {
        let Some(meta) = self.engine_ui.meta.track_meta.get(track_id).cloned() else {
            return;
        };
        let Some(orig) = self.track_by_id(track_id).cloned() else {
            return;
        };
        let Some(genre) = meta
            .genre
            .as_deref()
            .map(str::trim)
            .filter(|g| !g.is_empty() && *g != orig.genre)
        else {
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
        match self.audio.send(OrbisCommand::StageTagEdits {
            patches: vec![patch],
            dry_run: false,
        }) {
            OrbisResponse::TagPreview { applied: true, .. } => {
                if let Some(&idx) = self.track_index.get(track_id)
                    && let Some(tr) = self.tracks.get_mut(idx)
                {
                    tr.genre = genre.to_string();
                    if self.store.save_user_tracks(&[tr.clone()]).is_err() {
                        self.toast_error(
                            "Updated audio tag, but failed to persist track in SQLite",
                        );
                        return;
                    }
                }
                self.tracks_view.invalidate_cache();
                self.toast_success(format!("Applied genre tag \"{genre}\""));
            }
            OrbisResponse::Error { message, .. } => self.toast_error(message),
            _ => {}
        }
    }
}
