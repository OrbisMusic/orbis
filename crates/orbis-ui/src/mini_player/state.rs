use super::window_ctl::SavedWindowState;
use orbis_types::AudioTargetInfo;

pub const MINI_STAGE_WIDTH: f32 = 336.0;
pub const MINI_STAGE_HEIGHT: f32 = 500.0;
pub const MINI_COMPACT_WIDTH: f32 = 368.0;
pub const MINI_COMPACT_HEIGHT: f32 = 138.0;
pub const MINI_DRAWER_HEIGHT: f32 = 204.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MiniLayout {
    #[default]
    Stage,
    Compact,
}

impl MiniLayout {
    pub fn toggle(self) -> Self {
        match self {
            Self::Stage => Self::Compact,
            Self::Compact => Self::Stage,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MiniDrawer {
    #[default]
    None,
    Queue,
    Output,
}

#[derive(Debug, Clone, Default)]
pub struct MiniPlayerState {
    pub active: bool,
    pub sticky: bool,
    pub layout: MiniLayout,
    pub drawer: MiniDrawer,
    pub saved_window: Option<SavedWindowState>,
    pub output_devices: Vec<AudioTargetInfo>,
}

impl MiniPlayerState {
    pub fn target_size(&self) -> (f32, f32) {
        let (w, base_h) = match self.layout {
            MiniLayout::Stage => (MINI_STAGE_WIDTH, MINI_STAGE_HEIGHT),
            MiniLayout::Compact => (MINI_COMPACT_WIDTH, MINI_COMPACT_HEIGHT),
        };
        let extra = if self.drawer == MiniDrawer::None { 0.0 } else { MINI_DRAWER_HEIGHT };
        (w, base_h + extra)
    }

    pub fn saved_behavior(&self) -> Option<u64> {
        self.saved_window.map(|s| s.collection_behavior)
    }

    pub fn toggle_drawer(&mut self, target: MiniDrawer) -> MiniDrawer {
        self.drawer = if self.drawer == target { MiniDrawer::None } else { target };
        self.drawer
    }

    pub fn close_drawer(&mut self) -> bool {
        if self.drawer == MiniDrawer::None {
            false
        } else {
            self.drawer = MiniDrawer::None;
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_stage_compact_and_drawer_dimensions() {
        let mut st = MiniPlayerState::default();
        assert_eq!(st.target_size(), (MINI_STAGE_WIDTH, MINI_STAGE_HEIGHT));

        assert_eq!(st.toggle_drawer(MiniDrawer::Queue), MiniDrawer::Queue);
        assert_eq!(st.target_size(), (MINI_STAGE_WIDTH, MINI_STAGE_HEIGHT + MINI_DRAWER_HEIGHT));

        st.layout = st.layout.toggle();
        assert_eq!(st.layout, MiniLayout::Compact);
        assert_eq!(st.target_size(), (MINI_COMPACT_WIDTH, MINI_COMPACT_HEIGHT + MINI_DRAWER_HEIGHT));

        assert_eq!(st.toggle_drawer(MiniDrawer::Queue), MiniDrawer::None);
        assert_eq!(st.target_size(), (MINI_COMPACT_WIDTH, MINI_COMPACT_HEIGHT));
        assert!(!st.close_drawer());
    }

    #[test]
    fn mini_player_icons_and_i18n_keys_resolve() {
        use crate::assets::OrbisAssets;
        use crate::i18n::t;
        use gpui::AssetSource;
        use orbis_types::LocaleId;

        for icon in ["mini-player", "pin", "pin-fill", "maximize-2", "mini-compact", "mini-stage"] {
            let loaded = OrbisAssets.load(&format!("icons/{icon}.svg")).unwrap();
            assert!(loaded.is_some(), "missing SVG asset icons/{icon}.svg");
        }
        for key in ["shortcut.mini_player", "mini.pin", "mini.pinned", "mini.output", "mini.toast_pinned", "mini.toast_unpinned"] {
            assert_ne!(t(LocaleId::En, key), key, "missing i18n key {key}");
        }
    }
}
