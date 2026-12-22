use super::boombox::Grab;
use super::head;
use super::window_ctl::SavedWindowState;
use orbis_deck::{BlockContent, LayoutNodeV2, LayoutTree, NativeSlot};
use std::time::{Duration, Instant};

/// Which of the small players the layout shows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Look {
    #[default]
    Steel,
    Boombox,
    Pocket,
    Head,
    /// A layout with its own `window`, drawn by mods: the size of its window on screen.
    Own {
        w: f32,
        h: f32,
        shaped: bool,
    },
}

impl Look {
    /// The player that is the whole layout.
    pub fn of(tree: &LayoutTree, zoom: f32) -> Option<Self> {
        let native = if let LayoutNodeV2::Block { content: BlockContent::Native { native }, .. } = &tree.root { Some(*native) } else { None };
        match native {
            Some(NativeSlot::MiniPlayer) => Some(Self::Steel),
            Some(NativeSlot::BoomboxAmp) => Some(Self::Boombox),
            Some(NativeSlot::PocketAmp) => Some(Self::Pocket),
            Some(NativeSlot::HeadAmp) => Some(Self::Head),
            // The amp skins have windows of their own.
            Some(NativeSlot::ClassicAmp | NativeSlot::FloatAmp | NativeSlot::CobaltAmp) => None,
            _ => tree.window.map(|w| Self::Own { w: w.width * zoom, h: w.height * zoom, shaped: w.shaped }),
        }
    }

    pub fn window_size(self) -> (f32, f32) {
        match self {
            Self::Steel => (MINI_WIDTH, MINI_HEIGHT),
            Self::Boombox => (654.0, 324.0),
            Self::Pocket => (255.0, 297.0),
            Self::Head => (head::W, head::H),
            Self::Own { w, h, .. } => (w, h),
        }
    }
}

pub const MINI_WIDTH: f32 = 488.0;
pub const MINI_HEIGHT: f32 = 181.0;
const HUD_TTL: Duration = Duration::from_millis(1350);
const KNOB_LABEL_TTL: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Default)]
pub struct MiniPlayerState {
    /// The layout in use is a small player, native or a mod's, and the window has its size (`OrbisApp::mini_sync`).
    pub active: bool,
    /// The player shown while `active`.
    pub look: Look,
    /// Settings is open under the player, in a window grown for it (`page`).
    pub page: bool,
    /// The size last given to the window.
    pub fitted: (f32, f32),
    /// What the pointer holds on the Boombox, Pocket and Head players.
    pub grab: Option<Grab>,
    /// Their clock shows the time played instead of the time left.
    pub count_up: bool,
    /// How far the two speaker cones are out, 0..=1.
    pub cones: std::cell::Cell<[f32; 2]>,
    pub head: head::HeadState,
    /// The theme to go back to.
    pub back: Option<String>,
    pub sticky: bool,
    pub saved_window: Option<SavedWindowState>,
    pub hud_text: Option<String>,
    pub hud_until: Option<Instant>,
    pub scroll_accum: f32,
    /// Volume to restore when DIM is switched off.
    pub dim_restore: Option<u8>,
    /// Knob grab: (last pointer angle°, unrounded volume) while the mouse is held.
    pub knob_drag: Option<(f32, f32)>,
    /// Knob centre in window coords, refreshed every paint.
    pub knob_center: Option<(f32, f32)>,
    /// Knob physics: drawn position (volume units), its spring velocity, fling velocity (vol/s),
    /// unrounded fling volume, last physics step and last drag move.
    pub knob_vis: f32,
    pub knob_vis_vel: f32,
    pub knob_fling_vel: f32,
    pub knob_fling_acc: f32,
    pub knob_step_at: Option<Instant>,
    pub knob_moved_at: Option<Instant>,
    /// Big volume readout in the knob's centre shows until this instant.
    pub knob_label_until: Option<Instant>,
    /// Title marquee: measured line width, visible width, track it was started for, and its start time.
    pub title_w: f32,
    pub title_view_w: f32,
    pub marquee_key: String,
    pub marquee_t0: Option<Instant>,
    /// (track id, file size label): stat once per track, not every frame.
    pub size_label: std::cell::RefCell<(String, String)>,
}

impl MiniPlayerState {
    /// The window has the outline of what is drawn in it.
    pub fn is_shaped(&self) -> bool {
        self.active && (self.page || !matches!(self.look, Look::Steel | Look::Own { shaped: false, .. }))
    }

    /// The player's own part of the window, with the drawers that are open.
    pub fn player_size(&self) -> (f32, f32) {
        let (w, h) = self.look.window_size();
        (if self.look == Look::Head && self.head.open { w + 2.0 * head::DRAWER } else { w }, h)
    }

    pub fn window_size(&self, zoom: f32) -> (f32, f32) {
        let (w, h) = self.player_size();
        if self.page { (w.max(super::page::W * zoom), h + (super::page::GAP + super::page::H) * zoom) } else { (w, h) }
    }

    /// The app's own small player is all there is on screen.
    pub fn is_native(&self) -> bool {
        self.active && !matches!(self.look, Look::Own { .. })
    }

    pub fn saved_behavior(&self) -> Option<u64> {
        self.saved_window.map(|s| s.collection_behavior)
    }

    pub fn show_hud(&mut self, text: impl Into<String>, now: Instant) {
        self.hud_text = Some(text.into());
        self.hud_until = Some(now + HUD_TTL);
    }

    pub fn flash_knob_value(&mut self, now: Instant) {
        self.knob_label_until = Some(now + KNOB_LABEL_TTL);
    }

    /// Readout opacity: full, then a 300ms fade at the end.
    pub fn knob_label_alpha(&self, now: Instant) -> f32 {
        self.knob_label_until.map_or(0.0, |t| (t.saturating_duration_since(now).as_secs_f32() / 0.3).min(1.0))
    }

    pub fn active_hud(&self, now: Instant) -> Option<&str> {
        let until = self.hud_until?;
        if now < until { self.hud_text.as_deref() } else { None }
    }

    pub fn tick_hud(&mut self, now: Instant) -> bool {
        if let Some(until) = self.hud_until
            && now >= until
        {
            self.hud_until = None;
            self.hud_text = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn hud_lifecycle_expires_cleanly_and_dimensions_are_horizontal() {
        const { assert!(MINI_WIDTH > MINI_HEIGHT * 2.5) };
        let mut st = MiniPlayerState::default();
        let t0 = Instant::now();
        assert!(st.active_hud(t0).is_none());
        st.show_hud("Vol 76%", t0);
        assert_eq!(st.active_hud(t0 + Duration::from_millis(500)), Some("Vol 76%"));
        assert!(!st.tick_hud(t0 + Duration::from_millis(500)));
        assert!(st.tick_hud(t0 + Duration::from_millis(1500)));
        assert!(st.active_hud(t0 + Duration::from_millis(1500)).is_none());
    }

    #[test]
    fn mini_player_icons_and_i18n_keys_resolve() {
        use crate::assets::OrbisAssets;
        use crate::i18n::t;
        use gpui::AssetSource;
        use orbis_types::LocaleId;

        for icon in ["mini-player", "pin", "pin-fill", "maximize-2"] {
            let loaded = OrbisAssets.load(&format!("icons/{icon}.svg")).unwrap();
            assert!(loaded.is_some(), "missing SVG asset icons/{icon}.svg");
        }
        for key in ["shortcut.mini_player", "mini.pin", "mini.pinned", "mini.toast_pinned", "mini.toast_unpinned", "mini.muted"] {
            assert_ne!(t(LocaleId::En, key), key, "missing i18n key {key}");
        }
    }
}
