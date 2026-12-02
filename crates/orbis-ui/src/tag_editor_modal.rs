use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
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
        let resp = self.audio.send(OrbisCommand::StageTagEdits { patches: vec![patch], dry_run: true });
        if let Some(ref mut e) = self.engine_ui.tag_editor {
            match resp {
                OrbisResponse::TagPreview { diffs, .. } => {
                    e.preview_diffs = diffs;
                    e.error = None;
                }
                OrbisResponse::Error { message, .. } => e.error = Some(message),
                _ => {}
            }
        }
    }

    pub fn apply_tag_edits(&mut self) {
        let loc = self.session.locale;
        let Some(ref ed) = self.engine_ui.tag_editor else { return };
        let Some(orig) = self.track_by_id(&ed.track_id).cloned() else { return };
        let Some(patch) = ed.build_patch(&orig) else {
            self.notify_toast(t(loc, "tags.no_changes"));
            return;
        };
        match self.audio.send(OrbisCommand::StageTagEdits { patches: vec![patch.clone()], dry_run: false }) {
            OrbisResponse::TagPreview { applied: true, .. } => {
                let mut saved = true;
                if let Some(&idx) = self.track_index.get(&patch.track_id)
                    && let Some(tr) = std::sync::Arc::make_mut(&mut self.tracks).get_mut(idx)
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
                    saved = self.store.save_user_tracks(std::slice::from_ref(tr)).is_ok();
                }
                self.tracks_rev = self.tracks_rev.wrapping_add(1);
                self.engine_ui.tag_editor = None;
                self.close_modal();
                // The file tags are written either way; only the library copy failed to save.
                if saved {
                    self.toast_success(t(loc, "tags.applied_toast"));
                } else {
                    self.toast_error(t(loc, "toast.meta_tag_persist_failed"));
                }
            }
            OrbisResponse::Error { message, .. } => {
                if let Some(ref mut e) = self.engine_ui.tag_editor {
                    e.error = Some(message.clone());
                }
                self.toast_error(message);
            }
            _ => {}
        }
    }
}

pub fn render_tag_editor_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(ref ed) = app.engine_ui.tag_editor else {
        return (t(loc, "tags.modal_title").into(), div().into_any_element());
    };
    let fields = [
        (0u8, t(loc, "tags.field_title"), ed.title.clone()),
        (1u8, t(loc, "tags.field_artist"), ed.artist.clone()),
        (2u8, t(loc, "tags.field_album"), ed.album.clone()),
        (3u8, t(loc, "tags.field_genre"), ed.genre.clone()),
    ];
    let inputs: Vec<AnyElement> = fields
        .into_iter()
        .map(|(idx, label, val)| {
            let active = ed.active_field == idx;
            div()
                .id(("tag-field", usize::from(idx)))
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .cursor_pointer()
                .child(div().text_size(p.text(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(if active { p.accent } else { p.subtle }).child(label))
                .child(
                    div()
                        .w_full()
                        .px(p.px(12.0))
                        .py(p.px(9.0))
                        .rounded(p.r(8.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(if active { p.accent } else { p.edge })
                        .min_h(p.px(36.0))
                        .flex()
                        .items_center()
                        .text_size(p.text(13.2))
                        .child(crate::text_field::field_text(&val, "", active, 15.0, p)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ref mut st) = this.engine_ui.tag_editor {
                        st.active_field = idx;
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let diff_rows: Vec<AnyElement> = ed
        .preview_diffs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            div()
                .id(("tag-diff", i))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(d.field.to_uppercase()))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.ink).truncate().child(format!("{} -> {}", d.before, d.after)))
                .into_any_element()
        })
        .collect();

    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .children(inputs)
        .when_some(ed.error.clone(), |el, err| {
            el.child(div().px(p.px(10.0)).py(p.px(7.0)).rounded(p.r(7.0)).bg(p.active_bg).text_size(p.text(12.0)).text_color(p.accent).child(err))
        })
        .when(!diff_rows.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tags.diff_heading")))
                    .children(diff_rows),
            )
        })
        .child(
            div()
                .mt(p.px(4.0))
                .flex()
                .items_center()
                .justify_end()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("tag-preview-btn")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "tags.preview_btn"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.preview_tag_edits();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("tag-apply-btn")
                        .h(p.px(34.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .text_size(p.text(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "tags.apply_btn"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_tag_edits();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element();
    (t(loc, "tags.modal_title").into(), body)
}
