use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ColorMode {
    #[default]
    Dark,
    Light,
}

impl ColorMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn is_light(self) -> bool {
        matches!(self, Self::Light)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum LocaleId {
    #[default]
    En,
    Vi,
    Ja,
}

impl LocaleId {
    pub const ALL: [Self; 3] = [Self::En, Self::Vi, Self::Ja];

    pub fn next(self) -> Self {
        match self {
            Self::En => Self::Vi,
            Self::Vi => Self::Ja,
            Self::Ja => Self::En,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Vi => "vi",
            Self::Ja => "ja",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum DeckThemeId {
    #[default]
    ObsidianLavender,
    WarmAnalogAmber,
    MidnightCyan,
    GraphiteStudio,
    EmeraldMoss,
    RoseQuartz,
    CoralEmber,
    SapphireBlue,
}

impl DeckThemeId {
    pub const ALL: [Self; 8] = [
        Self::ObsidianLavender,
        Self::WarmAnalogAmber,
        Self::MidnightCyan,
        Self::GraphiteStudio,
        Self::EmeraldMoss,
        Self::RoseQuartz,
        Self::CoralEmber,
        Self::SapphireBlue,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ObsidianLavender => "Obsidian Lavender (Default)",
            Self::WarmAnalogAmber => "McIntosh Warm Amber",
            Self::MidnightCyan => "Midnight Phosphor Cyan",
            Self::GraphiteStudio => "Minimal Graphite Studio",
            Self::EmeraldMoss => "Emerald Moss",
            Self::RoseQuartz => "Rose Quartz",
            Self::CoralEmber => "Coral Ember",
            Self::SapphireBlue => "Sapphire Blue",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LayoutSlots {
    /// Legacy: the sidebar can no longer be hidden; kept so old sessions still deserialize.
    pub show_sidebar: bool,
    pub sidebar_blur: bool,
    pub show_hero: bool,
    pub show_shelf: bool,
    pub shelf_rows: u8,
    pub show_up_next: bool,
    pub show_menubar_marquee: bool,
    pub logo_pulse: bool,
    /// Dock icon shows the playing track's cover (macOS).
    pub dock_cover_art: bool,
    pub home_recent: bool,
    pub home_artists: bool,
    pub home_rated: bool,
    pub home_stats: bool,
    /// Spectrogram button next to the karaoke mic in the player bar.
    pub player_spectrogram: bool,
}

impl Default for LayoutSlots {
    fn default() -> Self {
        Self {
            show_sidebar: true,
            sidebar_blur: true,
            show_hero: true,
            show_shelf: true,
            shelf_rows: 2,
            show_up_next: true,
            show_menubar_marquee: true,
            logo_pulse: false,
            dock_cover_art: false,
            home_recent: true,
            home_artists: true,
            home_rated: true,
            home_stats: true,
            player_spectrogram: true,
        }
    }
}

impl LayoutSlots {
    pub fn clamped_shelf_rows(self) -> usize {
        (self.shelf_rows as usize).clamp(1, 4)
    }
}
