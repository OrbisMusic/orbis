use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SplitDir {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DockSide {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Titlebar,
    Sidebar,
    Hero,
    Shelf,
    UpNext,
    PlayerBar,
    VuRack,
    Spectrum,
    LensDrawer,
    JsWidget(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayoutNode {
    Split {
        id: String,
        direction: SplitDir,
        ratio: f32,
        visible: bool,
        children: Vec<LayoutNode>,
    },
    Stack {
        id: String,
        visible: bool,
        children: Vec<LayoutNode>,
    },
    Dock {
        id: String,
        side: DockSide,
        size_px: f32,
        visible: bool,
        child: Box<LayoutNode>,
    },
    Overlay {
        id: String,
        visible: bool,
        child: Box<LayoutNode>,
    },
    Slot {
        id: String,
        slot: SlotKind,
        visible: bool,
    },
}

pub const MAX_LAYOUT_NODES: usize = 64;
pub const MAX_JS_WIDGET_SLOTS: usize = 2;

impl LayoutNode {
    pub fn id(&self) -> &str {
        match self {
            Self::Split { id, .. }
            | Self::Stack { id, .. }
            | Self::Dock { id, .. }
            | Self::Overlay { id, .. }
            | Self::Slot { id, .. } => id,
        }
    }

    pub fn normalize(&mut self) {
        let mut nodes = 0_usize;
        let mut js_slots = 0_usize;
        self.normalize_bounded(&mut nodes, &mut js_slots);
    }

    fn normalize_bounded(&mut self, nodes: &mut usize, js_slots: &mut usize) {
        *nodes = nodes.saturating_add(1);
        match self {
            Self::Split { ratio, children, .. } => {
                *ratio = if ratio.is_finite() { ratio.clamp(0.1, 0.9) } else { 0.5 };
                let avail = MAX_LAYOUT_NODES.saturating_sub(*nodes);
                children.truncate(avail);
                for c in children { c.normalize_bounded(nodes, js_slots); }
            }
            Self::Stack { children, .. } => {
                let avail = MAX_LAYOUT_NODES.saturating_sub(*nodes);
                children.truncate(avail);
                for c in children { c.normalize_bounded(nodes, js_slots); }
            }
            Self::Dock { size_px, child, .. } => {
                *size_px = if size_px.is_finite() { size_px.clamp(48.0, 640.0) } else { 240.0 };
                child.normalize_bounded(nodes, js_slots);
            }
            Self::Overlay { child, .. } => child.normalize_bounded(nodes, js_slots),
            Self::Slot { slot, visible, .. } => {
                if matches!(slot, SlotKind::JsWidget(_)) {
                    if *js_slots >= MAX_JS_WIDGET_SLOTS {
                        *visible = false;
                    } else {
                        *js_slots += 1;
                    }
                }
            }
        }
    }

    pub fn toggle_node(&mut self, target_id: &str) -> bool {
        if self.id() == target_id {
            match self {
                Self::Split { visible, .. }
                | Self::Stack { visible, .. }
                | Self::Dock { visible, .. }
                | Self::Overlay { visible, .. }
                | Self::Slot { visible, .. } => *visible = !*visible,
            }
            return true;
        }
        match self {
            Self::Split { children, .. } | Self::Stack { children, .. } => {
                children.iter_mut().any(|c| c.toggle_node(target_id))
            }
            Self::Dock { child, .. } | Self::Overlay { child, .. } => child.toggle_node(target_id),
            Self::Slot { .. } => false,
        }
    }

    pub fn resize_node(&mut self, target_id: &str, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        if self.id() == target_id {
            match self {
                Self::Split { ratio, .. } => { *ratio = value.clamp(0.1, 0.9); return true; }
                Self::Dock { size_px, .. } => { *size_px = value.clamp(48.0, 640.0); return true; }
                _ => return false,
            }
        }
        match self {
            Self::Split { children, .. } | Self::Stack { children, .. } => {
                children.iter_mut().any(|c| c.resize_node(target_id, value))
            }
            Self::Dock { child, .. } | Self::Overlay { child, .. } => child.resize_node(target_id, value),
            Self::Slot { .. } => false,
        }
    }

    pub fn collect_visible_slots(&self, out: &mut Vec<SlotKind>) {
        match self {
            Self::Split { visible, children, .. } | Self::Stack { visible, children, .. } => {
                if *visible {
                    for c in children { c.collect_visible_slots(out); }
                }
            }
            Self::Dock { visible, child, .. } | Self::Overlay { visible, child, .. } => {
                if *visible { child.collect_visible_slots(out); }
            }
            Self::Slot { visible, slot, .. } => {
                if *visible { out.push(slot.clone()); }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeckLayout {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub builtin: bool,
    pub root: LayoutNode,
}

impl DeckLayout {
    pub fn from_json_or_safe(raw: &str) -> Self {
        serde_json::from_str::<Self>(raw)
            .map(|mut l| { l.root.normalize(); l })
            .unwrap_or_else(|_| crate::presets::studio_reference_layout())
    }

    pub fn clone_personal(&self, slug: &str) -> Self {
        let mut cloned = self.clone();
        cloned.id = format!("personal/{}", sanitize_slug(slug));
        cloned.name = format!("{} (Personal)", self.name);
        cloned.builtin = false;
        cloned
    }

    pub fn reset_safe() -> Self {
        crate::presets::studio_reference_layout()
    }
}

pub fn sanitize_slug(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() { "custom-deck".into() } else { trimmed.to_string() }
}
