use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    NowPlaying,
    Vu,
    Spectrum,
    UpNext,
    Lyrics,
    Fidelity,
    OrbitRadio,
    AlbumWall,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 8] =
        [Self::NowPlaying, Self::Vu, Self::Spectrum, Self::UpNext, Self::Lyrics, Self::Fidelity, Self::OrbitRadio, Self::AlbumWall];

    /// Kinds that animate every frame while audio plays.
    pub fn is_meter(self) -> bool {
        matches!(self, Self::NowPlaying | Self::Vu | Self::Spectrum | Self::Lyrics)
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::NowPlaying => "now_playing",
            Self::Vu => "vu",
            Self::Spectrum => "spectrum",
            Self::UpNext => "up_next",
            Self::Lyrics => "lyrics",
            Self::Fidelity => "fidelity",
            Self::OrbitRadio => "orbit_radio",
            Self::AlbumWall => "album_wall",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.slug() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetSize {
    S,
    M,
    L,
}

impl WidgetSize {
    /// Grid footprint in (columns, rows).
    pub fn cells(self) -> (u8, u8) {
        match self {
            Self::S => (2, 2),
            Self::M => (4, 2),
            Self::L => (4, 4),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetSkin {
    Glass,
    Analog,
    Neon,
}

impl WidgetSkin {
    pub fn from_slug(s: &str) -> Option<Self> {
        match s {
            "glass" => Some(Self::Glass),
            "analog" => Some(Self::Analog),
            "neon" => Some(Self::Neon),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetSpec {
    pub id: String,
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub col: u16,
    pub row: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<WidgetSkin>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub opts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetsFile {
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<WidgetSkin>,
    #[serde(default)]
    pub displays: BTreeMap<String, Vec<WidgetSpec>>,
}

impl Default for WidgetsFile {
    fn default() -> Self {
        Self { version: FILE_VERSION, skin: None, displays: BTreeMap::new() }
    }
}

impl WidgetsFile {
    pub fn widget_count(&self) -> usize {
        self.displays.values().map(Vec::len).sum()
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut WidgetSpec> {
        self.displays.values_mut().flat_map(|v| v.iter_mut()).find(|s| s.id == id)
    }
}

/// Widget skin > set skin > theme skin > Glass.
pub fn resolve_skin(widget: Option<WidgetSkin>, file: Option<WidgetSkin>, theme: Option<WidgetSkin>) -> WidgetSkin {
    widget.or(file).or(theme).unwrap_or(WidgetSkin::Glass)
}
