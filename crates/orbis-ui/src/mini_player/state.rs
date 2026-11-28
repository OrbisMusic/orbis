use super::window_ctl::SavedWindowState;
use std::time::{Duration, Instant};

pub const MINI_WIDTH: f32 = 368.0;
pub const MINI_HEIGHT: f32 = 92.0;
const HUD_TTL: Duration = Duration::from_millis(1350);

#[derive(Debug, Clone, Default)]
pub struct MiniPlayerState {
    pub active: bool,
    pub sticky: bool,
    pub saved_window: Option<SavedWindowState>,
    pub hud_text: Option<String>,
    pub hud_until: Option<Instant>,
    pub scroll_accum: f32,
}

impl MiniPlayerState {
    pub fn saved_behavior(&self) -> Option<u64> {
        self.saved_window.map(|s| s.collection_behavior)
    }

    pub fn show_hud(&mut self, text: impl Into<String>, now: Instant) {
        self.hud_text = Some(text.into());
        self.hud_until = Some(now + HUD_TTL);
    }

    pub fn active_hud(&self, now: Instant) -> Option<&str> {
        let until = self.hud_until?;
        (now < until).then(|| self.hud_text.as_deref()).flatten()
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
mod tests {
    use super::*;

    #[test]
    fn hud_lifecycle_expires_cleanly_and_dimensions_are_horizontal() {
        assert!(MINI_WIDTH > MINI_HEIGHT * 3.0);
        let mut st = MiniPlayerState::default();
        let t0 = Instant::now();
        assert!(st.active_hud(t0).is_none());
        st.show_hud("Vol 76%", t0);
        assert_eq!(
            st.active_hud(t0 + Duration::from_millis(500)),
            Some("Vol 76%")
        );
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
        for key in [
            "shortcut.mini_player",
            "mini.pin",
            "mini.pinned",
            "mini.toast_pinned",
            "mini.toast_unpinned",
            "mini.muted",
        ] {
            assert_ne!(t(LocaleId::En, key), key, "missing i18n key {key}");
        }
    }
}
