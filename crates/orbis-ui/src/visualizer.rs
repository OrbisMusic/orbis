//! Full-window MilkDrop visualizer: lactea renders on wgpu/Metal into a native `CAMetalLayer` laid over the
//! content area. A 60Hz render thread draws it, so GPUI itself only repaints when the layout moves.

use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, Window, canvas, div, rgb};

#[derive(Default)]
pub struct VisualizerState {
    pub open: bool,
    /// Covers the whole window (sidebar and player bar too) and puts it in macOS full screen.
    pub fullscreen: bool,
    /// We put the window into full screen, so leaving the mode restores it.
    native_fs: bool,
    /// Full screen: the pointer reached the bottom edge, so the player bar slides up (0..1 eased in `bar_t`).
    bar_want: bool,
    bar_t: f32,
    bar_at: Option<std::time::Instant>,
    /// `]` / `[` was pressed: flash the next preset's name once it is on screen.
    announce: bool,
    /// Settings preset browser: the group shown (`FAVORITES` for the starred list) and its presets.
    pub browse: Option<&'static str>,
    pub browse_list: Vec<String>,
    pub filter: String,
    pub filter_active: bool,
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    pub(crate) stage: Option<std::rc::Rc<mac::Stage>>,
}

impl VisualizerState {
    pub const AVAILABLE: bool = cfg!(all(target_os = "macos", feature = "visualizer"));
    pub const FAVORITES: &'static str = "\u{2605}";

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }
}

/// Keys that drive the open visualizer (fixed, not rebindable): key glyph, i18n label.
pub const KEYS: [(&str, &str); 6] =
    [("]", "viz.k_next"), ("[", "viz.k_prev"), ("L", "viz.k_lock"), ("H", "viz.k_fav"), ("F", "viz.k_full"), ("Esc", "viz.k_exit")];

/// `Group/Author - Title.milk` → `Author - Title`.
pub fn preset_label(rel: &str) -> &str {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    file.strip_suffix(".milk").or_else(|| file.strip_suffix(".MILK")).unwrap_or(file)
}

mod app;
#[cfg(all(target_os = "macos", feature = "visualizer"))]
mod browser;
#[cfg(all(target_os = "macos", feature = "visualizer"))]
#[allow(deprecated, unexpected_cfgs)]
mod mac;
#[cfg(all(target_os = "macos", feature = "visualizer"))]
pub(crate) mod presets;
#[cfg(all(target_os = "macos", feature = "visualizer"))]
mod settings;
#[cfg(all(target_os = "macos", feature = "visualizer"))]
pub use settings::render_settings_tab;

/// Black panel from the window top to the player bar (or the whole window in full screen); its canvas tells the native layer where to sit.
pub fn render_visualizer_overlay(app: &OrbisApp, p: Palette) -> AnyElement {
    let full = app.visualizer.fullscreen;
    // Ease-out: the bar rises quickly and settles.
    let reveal = {
        let t = app.visualizer.bar_t;
        1.0 - (1.0 - t) * (1.0 - t)
    };
    let left = if app.layout.sidebar_pinned() && !full { app.layout.sidebar_w } else { 0.0 };
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    let stage = app.visualizer.stage.clone();
    div()
        .id("visualizer-overlay")
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        // Up through the titlebar row in both modes; full screen also covers the sidebar and player bar.
        .absolute()
        .top_0()
        .left(p.px(left))
        .right_0()
        .bottom(p.px(if full { app.layout.player_h * reveal } else { app.layout.player_h }))
        .bg(rgb(0x000000))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    #[cfg(all(target_os = "macos", feature = "visualizer"))]
                    if let Some(s) = &stage {
                        s.place(bounds, window.scale_factor());
                    }
                    #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
                    let _ = (bounds, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// A preset group is downloading; the Settings spinner needs display-rate frames until it lands.
pub fn presets_busy() -> bool {
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    {
        presets::busy()
    }
    #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
    {
        false
    }
}

#[cfg(not(all(target_os = "macos", feature = "visualizer")))]
pub fn render_settings_tab(_: &OrbisApp, _: Palette, _: &mut gpui::Context<OrbisApp>) -> AnyElement {
    div().into_any_element()
}
