use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Full 33-token semantic color palette shared by Layout v2 shell, mods, and native views.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SemanticColors {
    pub canvas: String,
    pub rail: String,
    pub rail_glass: String,
    pub player: String,
    pub surface: String,
    pub raised: String,
    pub card: String,
    pub modal: String,
    pub hover: String,
    pub active_bg: String,
    pub active_glass: String,
    pub ink: String,
    pub nav_ink: String,
    pub subtle: String,
    pub muted: String,
    pub dim: String,
    pub edge: String,
    pub hairline: String,
    pub row_border: String,
    pub accent: String,
    pub accent_ink: String,
    pub primary_btn: String,
    pub primary_ink: String,
    pub badge_bg: String,
    pub badge_border: String,
    pub play_btn_bg: String,
    pub play_btn_ink: String,
    pub wave_idle: String,
    pub vol_track: String,
    pub danger: String,
    pub warning: String,
    pub success: String,
    pub backdrop: String,
}

impl Default for SemanticColors {
    fn default() -> Self {
        Self::default_dark()
    }
}

impl SemanticColors {
    /// Complete ordered list of all 33 semantic color token names.
    pub const TOKENS: &'static [&'static str] = &[
        "canvas",
        "rail",
        "rail_glass",
        "player",
        "surface",
        "raised",
        "card",
        "modal",
        "hover",
        "active_bg",
        "active_glass",
        "ink",
        "nav_ink",
        "subtle",
        "muted",
        "dim",
        "edge",
        "hairline",
        "row_border",
        "accent",
        "accent_ink",
        "primary_btn",
        "primary_ink",
        "badge_bg",
        "badge_border",
        "play_btn_bg",
        "play_btn_ink",
        "wave_idle",
        "vol_track",
        "danger",
        "warning",
        "success",
        "backdrop",
    ];

    /// Studio Reference dark semantic token defaults.
    pub fn default_dark() -> Self {
        Self {
            canvas: "#101014".into(),
            rail: "#141419".into(),
            rail_glass: "#0a0a0cd6".into(),
            player: "#18181e".into(),
            surface: "#16161c".into(),
            raised: "#1f1e26".into(),
            card: "#1b1b22".into(),
            modal: "#1a191f".into(),
            hover: "#24232c".into(),
            active_bg: "#292431".into(),
            active_glass: "#cbb5ff38".into(),
            ink: "#f4f3f7".into(),
            nav_ink: "#c8c5d4".into(),
            subtle: "#aaa8b5".into(),
            muted: "#92909f".into(),
            dim: "#6e6c7a".into(),
            edge: "#2b2a32".into(),
            hairline: "#ffffff14".into(),
            row_border: "#ffffff0f".into(),
            accent: "#cbb5ff".into(),
            accent_ink: "#22182d".into(),
            primary_btn: "#d1bbfa".into(),
            primary_ink: "#22182d".into(),
            badge_bg: "#cbb5ff29".into(),
            badge_border: "#473b56".into(),
            play_btn_bg: "#ede9f3".into(),
            play_btn_ink: "#141219".into(),
            wave_idle: "#625e6a".into(),
            vol_track: "#46434d".into(),
            danger: "#f87171".into(),
            warning: "#fbbf24".into(),
            success: "#4ade80".into(),
            backdrop: "#07070bcc".into(),
        }
    }

    /// Studio Reference light semantic token defaults.
    pub fn default_light() -> Self {
        Self {
            canvas: "#f6f5fa".into(),
            rail: "#eeecf5".into(),
            rail_glass: "#f9f8fce0".into(),
            player: "#fbfafe".into(),
            surface: "#ffffff".into(),
            raised: "#f1eff8".into(),
            card: "#ffffff".into(),
            modal: "#ffffff".into(),
            hover: "#ebe8f4".into(),
            active_bg: "#e6e0fa".into(),
            active_glass: "#6d4aff29".into(),
            ink: "#171522".into(),
            nav_ink: "#524e66".into(),
            subtle: "#524e66".into(),
            muted: "#6f6b82".into(),
            dim: "#8f8ba3".into(),
            edge: "#dedbe9".into(),
            hairline: "#00000016".into(),
            row_border: "#00000010".into(),
            accent: "#6d4aff".into(),
            accent_ink: "#ffffff".into(),
            primary_btn: "#6d4aff".into(),
            primary_ink: "#ffffff".into(),
            badge_bg: "#6d4aff1c".into(),
            badge_border: "#d0c3fc".into(),
            play_btn_bg: "#171522".into(),
            play_btn_ink: "#ffffff".into(),
            wave_idle: "#c8c4d6".into(),
            vol_track: "#d4d1de".into(),
            danger: "#dc2626".into(),
            warning: "#d97706".into(),
            success: "#16a34a".into(),
            backdrop: "#14122055".into(),
        }
    }

    /// Applies non-empty token overrides (e.g. from `settings.colors` or partial JSON maps).
    pub fn apply_overrides(&mut self, overrides: &BTreeMap<String, String>) {
        for (key, value) in overrides {
            let trimmed = value.trim();
            if !trimmed.is_empty()
                && let Some(slot) = self.slot_mut(key)
            {
                *slot = trimmed.to_string();
            }
        }
    }

    /// Returns a cloned copy patched with `overrides`.
    pub fn with_overrides(mut self, overrides: &BTreeMap<String, String>) -> Self {
        self.apply_overrides(overrides);
        self
    }

    fn slot_mut(&mut self, key: &str) -> Option<&mut String> {
        Some(match key {
            "canvas" => &mut self.canvas,
            "rail" => &mut self.rail,
            "rail_glass" => &mut self.rail_glass,
            "player" => &mut self.player,
            "surface" => &mut self.surface,
            "raised" => &mut self.raised,
            "card" => &mut self.card,
            "modal" => &mut self.modal,
            "hover" => &mut self.hover,
            "active_bg" => &mut self.active_bg,
            "active_glass" => &mut self.active_glass,
            "ink" => &mut self.ink,
            "nav_ink" => &mut self.nav_ink,
            "subtle" => &mut self.subtle,
            "muted" => &mut self.muted,
            "dim" => &mut self.dim,
            "edge" => &mut self.edge,
            "hairline" => &mut self.hairline,
            "row_border" => &mut self.row_border,
            "accent" => &mut self.accent,
            "accent_ink" => &mut self.accent_ink,
            "primary_btn" => &mut self.primary_btn,
            "primary_ink" => &mut self.primary_ink,
            "badge_bg" => &mut self.badge_bg,
            "badge_border" => &mut self.badge_border,
            "play_btn_bg" => &mut self.play_btn_bg,
            "play_btn_ink" => &mut self.play_btn_ink,
            "wave_idle" => &mut self.wave_idle,
            "vol_track" => &mut self.vol_track,
            "danger" => &mut self.danger,
            "warning" => &mut self.warning,
            "success" => &mut self.success,
            "backdrop" => &mut self.backdrop,
            _ => return None,
        })
    }
}
