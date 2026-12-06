use super::actions::{decode_render_preview, read_cover_file_capped};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, ObjectFit, PathPromptOptions, RenderImage, StatefulInteractiveElement, Styled, div, img, prelude::*,
};
use orbis_types::{CoverEdit, CoverSummary};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;

const MAX_ARTWORK_SIDE: u32 = 1200;

pub(super) fn render_artwork_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;

    let preview_box = div()
        .id("tag-art-drop")
        .w(p.px(196.0))
        .h(p.px(196.0))
        .rounded(p.r(12.0))
        .overflow_hidden()
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if st.art.staged.is_some() { p.accent } else { p.edge })
        .flex()
        .items_center()
        .justify_center()
        .drag_over::<gpui::ExternalPaths>(move |s, _, _, _| s.border_color(p.accent).bg(p.active_glass))
        .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
            if let Some(first) = paths.paths().first().cloned() {
                this.load_cover_from_path(first, cx);
            }
        }))
        .child(if matches!(st.art.staged, Some(CoverEdit::Remove)) {
            div().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "tags.art_will_remove")).into_any_element()
        } else if let Some(rimg) = st.art.staged_img.as_ref().or(st.art.preview_img.as_ref()) {
            img(Arc::clone(rimg)).size_full().object_fit(ObjectFit::Contain).into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(p.px(6.0))
                .child(icon_svg("disc-3", 28.0 * p.m.zoom, p.muted))
                .child(div().text_size(p.text(11.4)).text_color(p.muted).child(t(loc, "tags.art_drop_hint")))
                .into_any_element()
        });

    let info = match &st.art.staged {
        Some(CoverEdit::Remove) => t(loc, "tags.art_will_remove").into(),
        Some(CoverEdit::Replace { bytes, mime }) => {
            let kb = (bytes.len() / 1024).max(1);
            tf(loc, "tags.cover_same", &[("mime", mime), ("kb", &kb.to_string())])
        }
        None => match st.summary.as_ref().map(|s| &s.cover) {
            Some(CoverSummary::Same { width, height, byte_len, mime, folder_fallback }) => {
                let kb = (*byte_len / 1024).max(1);
                let dims = if *width > 0 && *height > 0 { format!("{width}x{height} · ") } else { String::new() };
                let tail = if *folder_fallback { " · folder" } else { "" };
                format!("{dims}{mime} · {kb} KB{tail}")
            }
            Some(CoverSummary::Mixed) => t(loc, "tags.cover_mixed").into(),
            _ => t(loc, "tags.cover_none").into(),
        },
    };

    let has_bytes = st.art.raw.is_some() || matches!(st.art.staged, Some(CoverEdit::Replace { .. }));
    let btn = |id: &'static str, lbl: &'static str, accent: bool, enabled: bool| {
        div()
            .id(id)
            .h(p.px(30.0))
            .px(p.px(12.0))
            .rounded(p.r(7.0))
            .border(p.bw())
            .border_color(if accent { p.accent } else { p.edge })
            .flex()
            .items_center()
            .cursor_pointer()
            .when(!enabled, |d| d.opacity(0.45))
            .hover(|s| s.bg(p.active_glass))
            .text_size(p.text(11.8))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if accent { p.accent } else { p.ink })
            .child(lbl)
    };

    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(preview_box)
        .child(div().text_size(p.text(11.8)).text_color(p.subtle).child(info))
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(p.px(8.0))
                .child(btn("tag-art-choose", t(loc, "tags.art_choose"), true, true).on_click(cx.listener(|this, _, _, cx| this.pick_artwork_file(cx))))
                .child(btn("tag-art-resize", t(loc, "tags.art_resize"), false, has_bytes).on_click(cx.listener(move |this, _, _, cx| {
                    if has_bytes {
                        this.downscale_artwork_staged(cx);
                    }
                })))
                .child(btn("tag-art-export", t(loc, "tags.art_export"), false, has_bytes).on_click(cx.listener(move |this, _, _, cx| {
                    if has_bytes {
                        this.export_artwork_to_folder(cx);
                    }
                })))
                .child(btn("tag-art-rm", t(loc, "tags.art_remove"), false, true).on_click(cx.listener(|this, _, _, cx| {
                    this.engine_ui.tag_inspector.art.staged = Some(CoverEdit::Remove);
                    this.engine_ui.tag_inspector.art.staged_img = None;
                    this.engine_ui.tag_inspector.preview = None;
                    this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                }))),
        )
        .into_any_element()
}

impl OrbisApp {
    pub fn pick_artwork_file(&mut self, cx: &mut Context<'_, Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(crate::i18n::t(self.session.locale, "tags.art_choose").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            if let Some(src) = paths.into_iter().next() {
                let _ = this.update(cx, |app, cx| app.load_cover_from_path(src, cx));
            }
        })
        .detach();
    }

    pub fn load_cover_from_path(&mut self, src: PathBuf, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            let loaded: Result<(Vec<u8>, String, Arc<RenderImage>), &'static str> = cx
                .background_executor()
                .spawn(async move {
                    let (mut bytes, mut mime) = read_cover_file_capped(&src)?;
                    if mime == "image/webp" {
                        let img = image::ImageReader::new(Cursor::new(&bytes))
                            .with_guessed_format()
                            .map_err(|_| "tags.art_invalid_image")?
                            .decode()
                            .map_err(|_| "tags.art_invalid_image")?;
                        let mut png = Vec::new();
                        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).map_err(|_| "tags.art_invalid_image")?;
                        bytes = png;
                        mime = "image/png".to_string();
                    }
                    let (rimg, _, _) = decode_render_preview(&bytes).ok_or("tags.art_invalid_image")?;
                    Ok((bytes, mime, rimg))
                })
                .await;
            let _ = this.update(cx, |app, cx| match loaded {
                Ok((bytes, mime, rimg)) => {
                    app.engine_ui.tag_inspector.art.staged = Some(CoverEdit::Replace { bytes, mime });
                    app.engine_ui.tag_inspector.art.staged_img = Some(rimg);
                    app.engine_ui.tag_inspector.preview = None;
                    app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                }
                Err(err_key) => {
                    app.toast_error(t(app.session.locale, err_key));
                    app.invalidate(Dirty::Toast, cx);
                }
            });
        })
        .detach();
    }

    pub fn downscale_artwork_staged(&mut self, cx: &mut Context<'_, Self>) {
        let bytes = match &self.engine_ui.tag_inspector.art.staged {
            Some(CoverEdit::Replace { bytes, .. }) => Some(bytes.clone()),
            _ => self.engine_ui.tag_inspector.art.raw.as_ref().map(|(b, ..)| b.clone()),
        };
        let Some(raw) = bytes else { return };
        cx.spawn(async move |this, cx| {
            let resized = cx
                .background_executor()
                .spawn(async move {
                    let img = image::ImageReader::new(Cursor::new(&raw)).with_guessed_format().ok()?.decode().ok()?;
                    let scaled = img.thumbnail(MAX_ARTWORK_SIDE, MAX_ARTWORK_SIDE);
                    let mut out = Vec::new();
                    scaled.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg).ok()?;
                    let rimg = decode_render_preview(&out)?.0;
                    Some((out, "image/jpeg".to_string(), rimg))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if let Some((bytes, mime, rimg)) = resized {
                    app.engine_ui.tag_inspector.art.staged = Some(CoverEdit::Replace { bytes, mime });
                    app.engine_ui.tag_inspector.art.staged_img = Some(rimg);
                    app.engine_ui.tag_inspector.preview = None;
                    app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                }
            });
        })
        .detach();
    }

    pub fn export_artwork_to_folder(&mut self, cx: &mut Context<'_, Self>) {
        let data = match &self.engine_ui.tag_inspector.art.staged {
            Some(CoverEdit::Replace { bytes, mime }) => Some((bytes.clone(), mime.clone())),
            _ => self.engine_ui.tag_inspector.art.raw.as_ref().map(|(b, m, ..)| (b.clone(), m.clone())),
        };
        let Some((bytes, mime)) = data else { return };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::t(self.session.locale, "tags.art_export").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let ext = if mime.contains("png") { "png" } else { "jpg" };
            let dest = dir.join(format!("cover.{ext}"));
            let ok = cx.background_executor().spawn(async move { std::fs::write(&dest, &bytes).is_ok() }).await;
            let _ = this.update(cx, |app, cx| {
                if ok {
                    app.toast_success(t(app.session.locale, "tags.art_exported_toast"));
                }
                app.invalidate(Dirty::Toast, cx);
            });
        })
        .detach();
    }
}
