use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocaleId(&'static str);

impl Default for LocaleId {
    fn default() -> Self {
        Self::En
    }
}

impl LocaleId {
    #[allow(non_upper_case_globals)]
    pub const En: Self = Self("en");
    #[allow(non_upper_case_globals)]
    pub const Vi: Self = Self("vi");
    #[allow(non_upper_case_globals)]
    pub const Ja: Self = Self("ja");
    pub const BUILTIN: [Self; 3] = [Self::En, Self::Vi, Self::Ja];

    /// Interns a locale code (e.g. `"en"`, `"fr"`, or legacy `"En"`), falling back to `En` if invalid.
    pub fn from_code(raw: &str) -> Self {
        let code = raw.trim();
        if code.is_empty() || code.len() > 16 || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Self::En;
        }
        if code.eq_ignore_ascii_case("en") {
            return Self::En;
        }
        if code.eq_ignore_ascii_case("vi") {
            return Self::Vi;
        }
        if code.eq_ignore_ascii_case("ja") {
            return Self::Ja;
        }
        let lower = code.to_ascii_lowercase();
        static INTERNED: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        let mut set = INTERNED.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(&existing) = set.get(lower.as_str()) {
            return Self(existing);
        }
        let leaked: &'static str = Box::leak(lower.into_boxed_str());
        set.insert(leaked);
        Self(leaked)
    }

    pub const fn code(self) -> &'static str {
        self.0
    }
}

impl Serialize for LocaleId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for LocaleId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_code(&raw))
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn locale_id_roundtrips_and_loads_legacy_variants() {
        assert_eq!(serde_json::from_str::<LocaleId>(r#""En""#).unwrap(), LocaleId::En);
        assert_eq!(serde_json::from_str::<LocaleId>(r#""Vi""#).unwrap(), LocaleId::Vi);
        assert_eq!(serde_json::from_str::<LocaleId>(r#""Ja""#).unwrap(), LocaleId::Ja);
        assert_eq!(serde_json::from_str::<LocaleId>(r#""""#).unwrap(), LocaleId::En);
        assert_eq!(LocaleId::from_code("../../etc/passwd"), LocaleId::En);
        assert_eq!(LocaleId::from_code("way_too_long_locale_code"), LocaleId::En);

        let fr: LocaleId = serde_json::from_str(r#""FR""#).unwrap();
        assert_eq!(fr, LocaleId::from_code("fr"));
        assert_eq!(serde_json::to_string(&fr).unwrap(), r#""fr""#);
        assert_eq!(serde_json::to_string(&LocaleId::Vi).unwrap(), r#""vi""#);
    }
}
