use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ModalKind, OrbisApp};
use orbis_types::{OrbisCommand, OrbisResponse, TagDiff, TagPatch, Track};

#[derive(Debug, Clone)]
pub struct TagEditorState {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub active_field: u8,
    pub preview_diffs: Vec<TagDiff>,
    pub error: Option<String>,
}

impl TagEditorState {
    pub fn from_track(tr: &Track) -> Self {
        Self {
            track_id: tr.id.clone(),
            title: tr.title.clone(),
            artist: tr.artist.clone(),
            album: tr.album.clone(),
            genre: tr.genre.clone(),
            active_field: 0,
            preview_diffs: Vec::new(),
            error: None,
        }
    }

    pub fn active_buf_mut(&mut self) -> &mut String {
        match self.active_field {
            0 => &mut self.title,
            1 => &mut self.artist,
            2 => &mut self.album,
            _ => &mut self.genre,
        }
    }

    pub fn cycle_field(&mut self) {
        self.active_field = (self.active_field + 1) % 4;
    }

    pub fn build_patch(&self, orig: &Track) -> Option<TagPatch> {
        let diff = |cur: &str, was: &str| {
            let trimmed = cur.trim();
            (!trimmed.is_empty() && trimmed != was).then(|| trimmed.to_string())
        };
        let patch = TagPatch {
            track_id: self.track_id.clone(),
            title: diff(&self.title, &orig.title),
            artist: diff(&self.artist, &orig.artist),
            album: diff(&self.album, &orig.album),
            genre: diff(&self.genre, &orig.genre),
        };
        if patch.title.is_none() && patch.artist.is_none() && patch.album.is_none() && patch.genre.is_none() { None } else { Some(patch) }
    }
}

impl OrbisApp {
    pub fn open_tag_editor(&mut self, track_id: &str) {
        if let Some(tr) = self.track_by_id(track_id).cloned() {
            self.engine_ui.tag_editor = Some(TagEditorState::from_track(&tr));
            self.modal = Some(ModalKind::TagEditor(tr.id));
        }
    }

    pub fn preview_tag_edits(&mut self) {
        let Some(ref ed) = self.engine_ui.tag_editor else { return };
        let Some(orig) = self.track_by_id(&ed.track_id).cloned() else { return };
        let Some(patch) = ed.build_patch(&orig) else {
            if let Some(ref mut e) = self.engine_ui.tag_editor {
                e.preview_diffs.clear();
                e.error = None;
            }
            return;
        };
        self.audio.request(OrbisCommand::StageTagEdits { patches: vec![patch], dry_run: true }, |app, resp, cx| {
            if let Some(ref mut e) = app.engine_ui.tag_editor {
                match resp {
                    OrbisResponse::TagPreview { diffs, .. } => {
                        e.preview_diffs = diffs;
                        e.error = None;
                    }
                    OrbisResponse::Error { message, .. } => e.error = Some(message),
                    _ => return,
                }
                app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
            }
        });
    }

    pub fn apply_tag_edits(&mut self) {
        let loc = self.session.locale;
        let Some(ref ed) = self.engine_ui.tag_editor else { return };
        let Some(orig) = self.track_by_id(&ed.track_id).cloned() else { return };
        let Some(patch) = ed.build_patch(&orig) else {
            self.notify_toast(t(loc, "tags.no_changes"));
            return;
        };
        self.audio.request(OrbisCommand::StageTagEdits { patches: vec![patch.clone()], dry_run: false }, move |app, resp, _| match resp {
            OrbisResponse::TagPreview { applied: true, .. } => {
                let mut write = None;
                if let Some(&idx) = app.track_index.get(&patch.track_id)
                    && let Some(tr) = std::sync::Arc::make_mut(&mut app.tracks).get_mut(idx)
                {
                    if let Some(v) = patch.title {
                        tr.title = v;
                    }
                    if let Some(v) = patch.artist {
                        tr.artist = v;
                    }
                    if let Some(v) = patch.album {
                        tr.album = v;
                    }
                    if let Some(v) = patch.genre {
                        tr.genre = v;
                    }
                    write = Some(orbis_types::StoreWrite::UserTracks(vec![tr.clone()]));
                }
                app.tracks_rev = app.tracks_rev.wrapping_add(1);
                app.engine_ui.tag_editor = None;
                app.close_modal();
                // The file tags are written either way; only the library copy failed to save.
                let toast = move |app: &mut OrbisApp, saved: bool| {
                    if saved {
                        app.toast_success(t(loc, "tags.applied_toast"));
                    } else {
                        app.toast_error(t(loc, "toast.meta_tag_persist_failed"));
                    }
                };
                match write {
                    Some(w) => app.store_write(w, move |app, res| toast(app, res.is_ok())),
                    None => toast(app, true),
                }
            }
            OrbisResponse::Error { message, .. } => {
                if let Some(ref mut e) = app.engine_ui.tag_editor {
                    e.error = Some(message.clone());
                }
                app.toast_error(message);
            }
            _ => {}
        });
    }
}
