//! Shared user avatar renderer and native photo picker helper.

use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ObjectFit, ParentElement, PathPromptOptions, Styled, StyledImage, div, img};
use orbis_types::{AvatarKind, UserProfile};
use std::path::PathBuf;

pub const PRESET_SPECS: [(&str, u32); 6] =
    [("orbit", 0x7C6AF2), ("disc-3", 0xE29D48), ("audio-lines", 0x38BDF8), ("aperture", 0xEC4899), ("compass", 0x34D399), ("music-2", 0xF97316)];

pub fn render_avatar_badge(profile: &UserProfile, size_px: f32, p: Palette) -> AnyElement {
    let base = div().size(p.px(size_px)).rounded(p.r(999.0)).overflow_hidden().flex().items_center().justify_center();
    match &profile.avatar {
        AvatarKind::CustomFile(path) if path.exists() => {
            base.border(p.bw()).border_color(p.badge_border).child(img(path.clone()).size_full().object_fit(ObjectFit::Cover)).into_any_element()
        }
        AvatarKind::Preset(idx) => {
            let (ico, hex) = PRESET_SPECS[(*idx as usize) % PRESET_SPECS.len()];
            let bg = gpui::rgb(hex);
            base.bg(bg).border(p.bw()).border_color(p.badge_border).child(icon_svg(ico, size_px * 0.48 * p.m.zoom, gpui::rgb(0xFFFFFF))).into_any_element()
        }
        _ => base
            .bg(p.active_glass)
            .border(p.bw())
            .border_color(p.badge_border)
            .text_size(p.text(size_px * 0.42))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.accent)
            .child(profile.initial_char())
            .into_any_element(),
    }
}

pub fn pick_and_save_avatar(cx: &mut Context<'_, OrbisApp>, prompt: &'static str) {
    let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(prompt.into()) });
    cx.spawn(async move |this, cx| {
        let Ok(Ok(Some(paths))) = rx.await else { return };
        let Some(src) = paths.into_iter().next() else { return };
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
        let allowed = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "heic" | "gif");
        if !allowed {
            return;
        }
        let dest_dir = orbis_types::app_support_dir().join("avatars");
        let dir_bg = dest_dir.clone();
        let saved: Option<PathBuf> = cx
            .background_executor()
            .spawn(async move {
                std::fs::create_dir_all(&dir_bg).ok()?;
                let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
                if let Ok(img) = image::open(&src) {
                    let dst = dir_bg.join(format!("avatar-{ts}.png"));
                    img.thumbnail(256, 256).save(&dst).ok()?;
                    return Some(dst);
                }
                let dst = dir_bg.join(format!("avatar-{ts}.{ext}"));
                std::fs::copy(&src, &dst).ok()?;
                Some(dst)
            })
            .await;
        let Some(dst) = saved else { return };
        let _ = this.update(cx, |app, cx| {
            let old_wizard = std::mem::replace(&mut app.wizard.avatar, AvatarKind::CustomFile(dst.clone()));
            app.wizard.touch();
            if !app.wizard.active {
                let old_profile = std::mem::replace(&mut app.user_profile.avatar, AvatarKind::CustomFile(dst.clone()));
                remove_stale_avatar(&old_profile, &dst, &dest_dir);
                app.save_user_profile();
            }
            if app.user_profile.avatar != old_wizard {
                remove_stale_avatar(&old_wizard, &dst, &dest_dir);
            }
            app.invalidate(Dirty::All, cx);
        });
    })
    .detach();
}

fn remove_stale_avatar(old: &AvatarKind, keep: &std::path::Path, dir: &std::path::Path) {
    if let AvatarKind::CustomFile(path) = old
        && path != keep
        && path.starts_with(dir)
    {
        let _ = std::fs::remove_file(path);
    }
}
