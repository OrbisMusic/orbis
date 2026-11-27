use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum DeckThemeId {
    #[default]
    ObsidianLavender,
    WarmAnalogAmber,
    MidnightCyan,
    GraphiteStudio,
}

impl DeckThemeId {
    pub const ALL: [Self; 4] = [
        Self::ObsidianLavender,
        Self::WarmAnalogAmber,
        Self::MidnightCyan,
        Self::GraphiteStudio,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ObsidianLavender => "Obsidian Lavender (Default)",
            Self::WarmAnalogAmber => "McIntosh Warm Amber",
            Self::MidnightCyan => "Midnight Phosphor Cyan",
            Self::GraphiteStudio => "Minimal Graphite Studio",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::ObsidianLavender => Self::WarmAnalogAmber,
            Self::WarmAnalogAmber => Self::MidnightCyan,
            Self::MidnightCyan => Self::GraphiteStudio,
            Self::GraphiteStudio => Self::ObsidianLavender,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct LayoutSlots {
    pub show_sidebar: bool,
    pub show_hero: bool,
    pub show_shelf: bool,
    pub show_up_next: bool,
    pub show_vu_strip: bool,
}

impl Default for LayoutSlots {
    fn default() -> Self {
        Self {
            show_sidebar: true,
            show_hero: true,
            show_shelf: true,
            show_up_next: true,
            show_vu_strip: false,
        }
    }
}
