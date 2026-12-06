use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ActiveNav, OrbisApp};
use gpui::Context;
use orbis_types::{InspectTagsRequest, OrbisCommand, OrbisResponse, QueryRequest, TagTarget};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

impl OrbisApp {
    pub fn open_tag_inspector(&mut self, target: Option<TagTarget>, label: String, cx: &mut Context<'_, Self>) {
        self.close_spectrogram();
        self.close_popover_menus();
        if let Some(prev) = self.engine_ui.tag_inspector.inspect_cancel.take() {
            prev.store(true, Ordering::Release);
        }
        self.engine_ui.tag_inspector.set_open(true);
        self.engine_ui.tag_inspector.reset_for_target(target, label);
        self.start_inspect_async(cx);
        self.refresh_tag_undo_async(cx);
        self.load_tag_action_groups_async(cx);
        self.invalidate_each([Dirty::Layer(LayerKind::Drawers), Dirty::Pages], cx);
    }

    pub fn open_tag_inspector_for_track(&mut self, track_id: &str, cx: &mut Context<'_, Self>) {
        let label = self.track_by_id(track_id).map(|t| t.title.clone()).unwrap_or_else(|| "1 track".into());
        self.engine_ui.tag_inspector.selection.set_single(track_id.to_string(), None);
        self.open_tag_inspector(Some(TagTarget::TrackIds { ids: vec![track_id.to_string()] }), label, cx);
    }

    pub fn open_tag_inspector_from_context(&mut self, cx: &mut Context<'_, Self>) {
        let loc = self.session.locale;
        match (&self.nav, self.selected_album.clone(), self.artists_view.selected_artist.clone(), self.tracks_view.selected_track.clone()) {
            (ActiveNav::Albums, Some(ck), _, _) => {
                let lbl = self.pages.album.row(0).map(|t| t.album.clone()).unwrap_or_else(|| t(loc, "nav.albums").into());
                self.open_tag_inspector(Some(TagTarget::Album { cluster_key: ck }), lbl, cx);
                return;
            }
            (ActiveNav::Artists, _, Some(ak), _) => {
                let lbl = self.pages.artist_detail(&ak).and_then(|d| d.as_ref().map(|a| a.name.clone())).unwrap_or_else(|| t(loc, "nav.artists").into());
                self.open_tag_inspector(Some(TagTarget::Artist { artist_key: ak }), lbl, cx);
                return;
            }
            (ActiveNav::Tracks, _, _, Some(tid)) => {
                self.open_tag_inspector_for_track(&tid, cx);
                return;
            }
            _ => {}
        }
        if let Some(scope) = self.active_table_scope() {
            self.drop_stale_select_all(scope);
            if let Some(existing) = self.engine_ui.tag_inspector.selection.to_target() {
                let lbl = self.engine_ui.tag_inspector.target_label.clone();
                self.open_tag_inspector(Some(existing), lbl, cx);
            } else {
                self.open_tag_inspector(None, t(loc, "tags.select_tracks").into(), cx);
            }
            return;
        }
        if let Some(cur) = self.current_track().cloned() {
            self.open_tag_inspector_for_track(&cur.id, cx);
        } else {
            self.engine_ui.tag_inspector.selection.clear();
            self.open_tag_inspector(None, t(loc, "tags.select_tracks").into(), cx);
        }
    }

    pub fn close_tag_inspector(&mut self) {
        if let Some(cancel) = self.engine_ui.tag_inspector.inspect_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.engine_ui.tag_inspector.set_open(false);
        self.engine_ui.tag_inspector.focus = None;
        self.engine_ui.tag_inspector.selection.clear();
    }

    pub(crate) fn start_inspect_async(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(prev) = self.engine_ui.tag_inspector.inspect_cancel.take() {
            prev.store(true, Ordering::Release);
        }
        let Some(target) = self.engine_ui.tag_inspector.target.clone() else {
            self.engine_ui.tag_inspector.loading = false;
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_req = Arc::clone(&cancel);
        let cancel_chk = Arc::clone(&cancel);
        self.engine_ui.tag_inspector.inspect_cancel = Some(cancel);
        self.engine_ui.tag_inspector.loading = true;
        let queries = self.queries.clone();
        self.audio.when(
            async move { queries.ask(|r| QueryRequest::InspectTags(InspectTagsRequest { target, cancel: cancel_req }, r)).await },
            move |app, res, cx| {
                if cancel_chk.load(Ordering::Acquire) {
                    return;
                }
                if let Some(sum) = res {
                    let sample_id = sum.sample_files.first().map(|f| f.track_id.clone());
                    app.engine_ui.tag_inspector.apply_summary(sum);
                    if let Some(tid) = sample_id {
                        app.load_artwork_preview_for_sample(tid, cx);
                    }
                } else {
                    app.engine_ui.tag_inspector.loading = false;
                }
                app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            },
        );
        let _ = cx;
    }

    pub(crate) fn load_artwork_preview_for_sample(&mut self, track_id: String, cx: &mut Context<'_, Self>) {
        let cached = self.track_by_id(&track_id).cloned();
        let queries = self.queries.clone();
        self.engine_ui.tag_inspector.art.loading = true;
        cx.spawn(async move |this, cx| {
            let tr = match cached {
                Some(t) => Some(t),
                None => queries.ask(|r| QueryRequest::Rows(vec![track_id.clone()], r)).await.and_then(|mut v| (!v.is_empty()).then(|| v.swap_remove(0))),
            };
            let Some(tr) = tr else {
                let _ = this.update(cx, |app, cx| {
                    app.engine_ui.tag_inspector.art.loading = false;
                    app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                });
                return;
            };
            let path = tr.audio_path.clone();
            let _ = this.update(cx, |app, _| {
                app.engine_ui.tag_inspector.art.loaded_for = Some(path.clone());
            });
            let embedded = queries.ask(|r| QueryRequest::ReadTrackCover(path.clone(), r)).await;
            let decoded = cx
                .background_executor()
                .spawn(async move {
                    let (bytes, mime) = embedded.or_else(|| read_folder_cover_fallback(&tr))?;
                    decode_render_preview(&bytes).map(|(rimg, w, h)| (bytes, mime, w, h, rimg))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.engine_ui.tag_inspector.art.loaded_for.as_ref() == Some(&path) {
                    app.engine_ui.tag_inspector.art.loading = false;
                    if let Some((bytes, mime, w, h, rimg)) = decoded {
                        app.engine_ui.tag_inspector.art.raw = Some((bytes, mime, w, h));
                        app.engine_ui.tag_inspector.art.preview_img = Some(rimg);
                    }
                    app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn refresh_tag_undo_async(&mut self, _cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        self.audio.when(async move { queries.ask(QueryRequest::RecentTagUndo).await.flatten() }, |app, res, cx| {
            app.engine_ui.tag_inspector.latest_undo = res;
            app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        });
    }

    pub(crate) fn send_tag_cmd(&mut self, cmd: OrbisCommand) {
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
            return;
        }
        self.audio.request(cmd, |app, resp, cx| {
            app.engine_ui.tag_inspector.preview_busy = false;
            match resp {
                OrbisResponse::TagPlanPreview(p) => {
                    app.engine_ui.tag_inspector.preview = Some(p);
                    app.engine_ui.tag_inspector.error = None;
                }
                OrbisResponse::TagJobStarted { job_id } => {
                    let total = app.engine_ui.tag_inspector.summary.as_ref().map_or(0, |s| s.track_count);
                    app.engine_ui.tag_inspector.active_job = Some((job_id, 0, total, 0));
                    app.engine_ui.tag_inspector.error = None;
                }
                OrbisResponse::Error { message, .. } => app.engine_ui.tag_inspector.error = Some(message),
                _ => {}
            }
            app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        });
    }
}

fn read_folder_cover_fallback(tr: &orbis_types::Track) -> Option<(Vec<u8>, String)> {
    if let Some(cp) = tr.cover_path.as_ref()
        && let Ok(pair) = read_cover_file_capped(cp)
    {
        return Some(pair);
    }
    let dir = tr.audio_path.parent()?;
    for name in ["cover.jpg", "cover.jpeg", "cover.png", "cover.webp", "folder.jpg", "folder.jpeg", "folder.png", "front.jpg", "front.png"] {
        if let Ok(pair) = read_cover_file_capped(&dir.join(name)) {
            return Some(pair);
        }
    }
    None
}

pub(super) fn read_cover_file_capped(path: &std::path::Path) -> Result<(Vec<u8>, String), &'static str> {
    let meta = std::fs::metadata(path).map_err(|_| "tags.art_invalid_image")?;
    if meta.len() > orbis_types::MAX_COVER_IMAGE_BYTES as u64 {
        return Err("tags.art_too_large");
    }
    let bytes = std::fs::read(path).map_err(|_| "tags.art_invalid_image")?;
    if bytes.is_empty() {
        return Err("tags.art_invalid_image");
    }
    Ok((bytes.clone(), detect_image_mime(&bytes).to_string()))
}

pub(super) fn detect_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

pub(super) fn decode_render_preview(bytes: &[u8]) -> Option<(Arc<gpui::RenderImage>, u32, u32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let dyn_img = reader.decode().ok()?;
    let (w, h) = (dyn_img.width(), dyn_img.height());
    let mut thumb = dyn_img.thumbnail(512, 512).to_rgba8();
    // GPUI image sprites expect BGRA pixel ordering (same as cover/cache.rs).
    for px in thumb.pixels_mut() {
        px.0.swap(0, 2);
    }
    Some((Arc::new(gpui::RenderImage::new([image::Frame::new(thumb)])), w, h))
}
