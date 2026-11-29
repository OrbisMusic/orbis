//! Optional Mini Player replacement mod with `[w, h]` sizing and native-capsule fallback.

use super::state::{MINI_HEIGHT, MINI_WIDTH};
use super::window_ctl;
use crate::shell_materializer::{MatCtx, materialize_ui_node, render_error_card};
use crate::shell_state::MINI_MOUNT_KEY;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_deck::MiniPlayerOverride;

/// What the Mini Player window shows.
#[derive(Debug, Clone, PartialEq)]
pub enum MiniView {
    Native,
    Mod { w: f32, h: f32 },
    Error { detail: String, w: f32, h: f32 },
}

impl MiniView {
    /// Floating window size for this view.
    pub fn window_size(&self) -> (f32, f32) {
        match self {
            Self::Native => (MINI_WIDTH, MINI_HEIGHT),
            Self::Mod { w, h } | Self::Error { w, h, .. } => (*w, *h),
        }
    }
}

fn clamp_dim(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Picks native capsule, mod, or error card; `fell_back` is the user's one-click native fallback.
pub fn resolve_mini_view(
    ov: Option<&MiniPlayerOverride>,
    mount_error: Option<&str>,
    fell_back: bool,
) -> MiniView {
    let Some(ov) = ov.filter(|_| !fell_back) else {
        return MiniView::Native;
    };
    let (w, h) = ov.size.map_or((MINI_WIDTH, MINI_HEIGHT), |[w, h]| {
        (
            clamp_dim(w, 200.0, 1200.0, MINI_WIDTH),
            clamp_dim(h, 60.0, 900.0, MINI_HEIGHT),
        )
    });
    match mount_error {
        Some(detail) => MiniView::Error {
            detail: detail.to_string(),
            w,
            h,
        },
        None => MiniView::Mod { w, h },
    }
}

impl OrbisApp {
    pub fn mini_view(&self) -> MiniView {
        let shell = &self.shell;
        let missing = (!shell.trees.contains_key(MINI_MOUNT_KEY)).then_some("mod is not mounted");
        let err = shell.mount_error(MINI_MOUNT_KEY).or(missing);
        resolve_mini_view(
            shell.workspace.theme.mini_player.as_ref(),
            err,
            shell.mini_fallback,
        )
    }

    /// One-click fallback from a failed Mini Player mod to the native capsule.
    pub fn use_native_mini(&mut self) {
        self.shell.mini_fallback = true;
        window_ctl::resize_mini_window(MINI_WIDTH, MINI_HEIGHT);
    }
}

/// Renders the mod or its error card; `None` means render the native capsule.
pub(super) fn render_mini_override(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let meter = app.audio.meter_snapshot();
    match app.mini_view() {
        MiniView::Native => None,
        MiniView::Mod { .. } => {
            let tree = app.shell.trees.get(MINI_MOUNT_KEY)?;
            let mc = MatCtx {
                app,
                p,
                meter: &meter,
                key: MINI_MOUNT_KEY,
            };
            let body = materialize_ui_node(&mc, tree, "0", cx);
            Some(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(body)
                    .into_any_element(),
            )
        }
        MiniView::Error { detail, .. } => Some(
            div()
                .size_full()
                .p(p.px(10.0))
                .bg(p.rail_glass)
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(render_error_card(crate::i18n::t(app.session.locale, "mini.mod_failed"), &detail, p))
                .child(
                    div()
                        .id("mini-native-fallback")
                        .px(p.px(10.0))
                        .py(p.px(5.0))
                        .rounded(p.r(8.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .text_size(p.text(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .child(crate::i18n::t(app.session.locale, "mini.use_native"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.use_native_mini();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        ),
    }
}
