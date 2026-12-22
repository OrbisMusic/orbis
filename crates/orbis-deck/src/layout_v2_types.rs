use serde::{Deserialize, Serialize};
use serde_json::Value;

/// All 31 native Orbis UI slots mountable inside a Layout v2 block.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum NativeSlot {
    Titlebar,
    Sidebar,
    PlayerBar,
    Stage,
    Home,
    Hero,
    Shelf,
    UpNext,
    Tracks,
    Albums,
    Genres,
    Queue,
    History,
    Favorites,
    ListenLater,
    Playlist,
    Settings,
    VuRack,
    Spectrum,
    Waveform,
    Peq,
    LensDrawer,
    FidelityPill,
    MiniPlayer,
    ClassicAmp,
    FloatAmp,
    CobaltAmp,
    BoomboxAmp,
    PocketAmp,
    HeadAmp,
    Empty,
}

impl NativeSlot {
    /// Complete ordered slice of all 31 native slot identifiers.
    pub const ALL: &'static [NativeSlot] = &[
        Self::Titlebar,
        Self::Sidebar,
        Self::PlayerBar,
        Self::Stage,
        Self::Home,
        Self::Hero,
        Self::Shelf,
        Self::UpNext,
        Self::Tracks,
        Self::Albums,
        Self::Genres,
        Self::Queue,
        Self::History,
        Self::Favorites,
        Self::ListenLater,
        Self::Playlist,
        Self::Settings,
        Self::VuRack,
        Self::Spectrum,
        Self::Waveform,
        Self::Peq,
        Self::LensDrawer,
        Self::FidelityPill,
        Self::MiniPlayer,
        Self::ClassicAmp,
        Self::FloatAmp,
        Self::CobaltAmp,
        Self::BoomboxAmp,
        Self::PocketAmp,
        Self::HeadAmp,
        Self::Empty,
    ];

    /// Returns the canonical snake_case slot name used in JSON and JS `native(slot)`.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Titlebar => "titlebar",
            Self::Sidebar => "sidebar",
            Self::PlayerBar => "player_bar",
            Self::Stage => "stage",
            Self::Home => "home",
            Self::Hero => "hero",
            Self::Shelf => "shelf",
            Self::UpNext => "up_next",
            Self::Tracks => "tracks",
            Self::Albums => "albums",
            Self::Genres => "genres",
            Self::Queue => "queue",
            Self::History => "history",
            Self::Favorites => "favorites",
            Self::ListenLater => "listen_later",
            Self::Playlist => "playlist",
            Self::Settings => "settings",
            Self::VuRack => "vu_rack",
            Self::Spectrum => "spectrum",
            Self::Waveform => "waveform",
            Self::Peq => "peq",
            Self::LensDrawer => "lens_drawer",
            Self::FidelityPill => "fidelity_pill",
            Self::MiniPlayer => "mini_player",
            Self::ClassicAmp => "classic_amp",
            Self::FloatAmp => "float_amp",
            Self::CobaltAmp => "cobalt_amp",
            Self::BoomboxAmp => "boombox_amp",
            Self::PocketAmp => "pocket_amp",
            Self::HeadAmp => "head_amp",
            Self::Empty => "empty",
        }
    }
}

/// Content hosted inside a Layout v2 leaf block or floating surface.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum BlockContent {
    Native {
        native: NativeSlot,
    },
    Mod {
        #[serde(rename = "mod")]
        mod_name: String,
        #[serde(default = "default_empty_object")]
        props: Value,
    },
}

/// Explicit pixel or flex-weight sizing for a Layout v2 node.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum NodeSize {
    Px { px: f32 },
    Weight { weight: f32 },
}

/// Uniform or `[vertical, horizontal]` padding in pixels.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum NodePadding {
    Uniform(f32),
    Symmetric([f32; 2]),
}

/// Token, color string, linear gradient, or image background specification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum BackgroundSpec {
    Solid(String),
    Gradient {
        gradient: [String; 2],
        #[serde(default)]
        angle: f32,
    },
    Image {
        image: String,
        #[serde(default)]
        fit: Option<String>,
    },
}

/// Border styling for a Layout v2 node.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BorderSpec {
    pub width: f32,
    pub color: String,
}

/// Interactive split divider styling for resizable containers.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DividerSpec {
    pub width: f32,
    pub color: String,
    pub hover: Option<String>,
    pub active: Option<String>,
}

/// Box-shadow toggle, preset token, or custom shadow definition.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ShadowSpec {
    Enabled(bool),
    Preset(String),
    Custom(Value),
}

/// Shared layout, box-model, and interaction properties on any `LayoutNodeV2`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NodeProps {
    pub id: Option<String>,
    pub size: Option<NodeSize>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub hidden: bool,
    pub padding: Option<NodePadding>,
    pub gap: Option<f32>,
    pub background: Option<BackgroundSpec>,
    pub border: Option<BorderSpec>,
    pub radius: Option<f32>,
    pub shadow: Option<ShadowSpec>,
    pub divider: Option<DividerSpec>,
    pub resizable: bool,
    pub window_drag: bool,
}

/// Active child selector for a `LayoutNodeV2::Stack` (child index or child node id).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum StackActive {
    Index(usize),
    Id(String),
}

/// Anchor edge for a floating overlay/drawer block.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FloatingEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Alignment along the anchored floating edge.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum FloatingAlign {
    #[serde(alias = "left", alias = "top")]
    Start,
    #[default]
    Center,
    #[serde(alias = "right", alias = "bottom")]
    End,
}

/// Native window titlebar presentation mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TitlebarMode {
    #[default]
    System,
    None,
}

/// The size of a player that is its own small window, in unzoomed points.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WindowSpec {
    pub width: f32,
    pub height: f32,
    /// No frame, shadow or backdrop: the window has the outline of what the layout draws.
    #[serde(default)]
    pub shaped: bool,
}

pub(crate) fn default_empty_object() -> Value {
    Value::Object(Default::default())
}
