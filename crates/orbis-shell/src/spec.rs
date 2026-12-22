use crate::anim::AnimSpec;
use crate::canvas::CanvasOps;
use crate::style::StyleSpec;
use orbis_deck::NativeSlot;
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// The declarative UI element kinds emitted by the `"orbis-ui"` QuickJS DSL.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiNodeKind {
    Div,
    HFlex,
    VFlex,
    Text {
        value: String,
    },
    Svg {
        path: String,
    },
    Image {
        path: String,
        #[serde(default)]
        fit: Option<String>,
    },
    /// The mod's own SVG, in full colour.
    Drawing {
        svg: SvgMarkup,
    },
    /// Shapes the UI draws itself, in every frame that needs it.
    Canvas {
        ops: CanvasOps,
    },
    Input {
        state_id: String,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        value: Option<String>,
    },
    Button {
        #[serde(default)]
        label: Option<String>,
    },
    ScrollArea {
        #[serde(default)]
        handle_id: Option<String>,
        #[serde(default)]
        axis: Option<String>,
        #[serde(default)]
        scroll_to: Option<ScrollTo>,
    },
    /// A list of `count` rows, of which the children are those from `first` on; `EventSpec::range` asks for others.
    VirtualList {
        count: usize,
        item_height: f32,
        #[serde(default)]
        first: usize,
        #[serde(default)]
        handle_id: Option<String>,
        #[serde(default)]
        scroll_to: Option<ScrollTo>,
    },
    NativeSlot {
        slot: NativeSlot,
    },
    VuMeter {
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        style: Option<String>,
    },
    Spectrum {
        #[serde(default)]
        bins: Option<u8>,
    },
    Waveform {
        #[serde(default)]
        interactive: Option<bool>,
    },
    CoverArt {
        #[serde(default)]
        track_id: Option<String>,
        #[serde(default)]
        radius: Option<f32>,
    },
    PeqCanvas {
        #[serde(default)]
        interactive: Option<bool>,
    },
    ErrorCard {
        title: String,
        detail: String,
    },
}

/// `ScrollHandle.scrollTo`: the `n`th call of the handle asked for this distance from the start; done once.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ScrollTo {
    pub n: u32,
    pub to: f32,
}

/// SVG text with its hash, made once: the UI looks a drawing up in every frame that shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct SvgMarkup {
    text: Arc<str>,
    hash: u64,
}

impl SvgMarkup {
    #[must_use]
    pub fn text(&self) -> &Arc<str> {
        &self.text
    }

    #[must_use]
    pub fn hash(&self) -> u64 {
        self.hash
    }
}

impl From<String> for SvgMarkup {
    fn from(text: String) -> Self {
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        Self { hash: h.finish(), text: text.into() }
    }
}

impl From<SvgMarkup> for String {
    fn from(svg: SvgMarkup) -> Self {
        svg.text.as_ref().into()
    }
}

/// Optional JS callback handler IDs registered on a [`UiNodeSpec`] element.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct EventSpec {
    pub click: Option<u32>,
    pub mouse_down: Option<u32>,
    pub hover: Option<u32>,
    pub key_down: Option<u32>,
    pub scroll_wheel: Option<u32>,
    pub window_mouse_move: Option<u32>,
    pub window_mouse_up: Option<u32>,
    pub size_change: Option<u32>,
    pub right_click: Option<u32>,
    pub mouse_up: Option<u32>,
    pub mouse_move: Option<u32>,
    /// Hears a press on the element, then the pointer wherever it goes until it is let go.
    pub drag: Option<u32>,
    /// Hears the element's own size, first and at every change.
    pub resize: Option<u32>,
    /// Hears which rows a [`UiNodeKind::VirtualList`] needs.
    pub range: Option<u32>,
    /// The pointer does not reach what lies under the element.
    pub block_pointer: bool,
    /// Words shown when the pointer rests on the element.
    pub tip: Option<String>,
    /// Pressing the element moves the window.
    pub window_drag: bool,
}

/// Serializable virtual UI node tree produced by QuickJS `View::render` and rendered by `orbis-ui`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiNodeSpec {
    #[serde(default)]
    pub id: Option<String>,
    pub kind: UiNodeKind,
    #[serde(default)]
    pub style: StyleSpec,
    #[serde(default)]
    pub events: EventSpec,
    #[serde(default)]
    pub anims: Vec<AnimSpec>,
    #[serde(default)]
    pub children: Vec<UiNodeSpec>,
}

impl UiNodeSpec {
    /// Nodes in this subtree, including itself.
    pub fn node_count(&self) -> usize {
        1 + self.children.iter().map(Self::node_count).sum::<usize>()
    }
}

impl Default for UiNodeSpec {
    fn default() -> Self {
        Self::new(UiNodeKind::Div)
    }
}

impl UiNodeSpec {
    /// Creates a node of `kind` with default styling, empty events, and no animations or children.
    #[must_use]
    pub fn new(kind: UiNodeKind) -> Self {
        Self { id: None, kind, style: StyleSpec::default(), events: EventSpec::default(), anims: Vec::new(), children: Vec::new() }
    }

    /// Creates an isolated [`UiNodeKind::ErrorCard`] node for a failed or tripped mod.
    #[must_use]
    pub fn error_card(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::new(UiNodeKind::ErrorCard { title: title.into(), detail: detail.into() })
    }
}
