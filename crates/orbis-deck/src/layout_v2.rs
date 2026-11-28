pub use crate::layout_state::{
    FloatingSnap, LayoutClickBaseline, LayoutClickState, load_layout_click_state,
    save_layout_click_state,
};
pub use crate::layout_v2_ops::studio_reference_layout_v2;
use crate::layout_v2_ops::{
    apply_node_overrides, collect_node_mods, is_stage_or_settings, node_has_stage_or_settings,
    validate_tree,
};
pub use crate::layout_v2_types::{
    BackgroundSpec, BlockContent, BorderSpec, DividerSpec, FloatingAlign, FloatingEdge, NativeSlot,
    NodePadding, NodeProps, NodeSize, ShadowSpec, StackActive, TitlebarMode,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Recursive Layout v2 container or leaf block node.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayoutNodeV2 {
    Row {
        #[serde(flatten)]
        props: NodeProps,
        #[serde(default)]
        children: Vec<LayoutNodeV2>,
    },
    Column {
        #[serde(flatten)]
        props: NodeProps,
        #[serde(default)]
        children: Vec<LayoutNodeV2>,
    },
    Stack {
        #[serde(flatten)]
        props: NodeProps,
        #[serde(default)]
        active: Option<StackActive>,
        #[serde(default)]
        header: Option<Box<LayoutNodeV2>>,
        #[serde(default)]
        children: Vec<LayoutNodeV2>,
    },
    Block {
        #[serde(flatten)]
        props: NodeProps,
        content: BlockContent,
    },
}

impl LayoutNodeV2 {
    /// Returns shared properties on this node.
    pub fn props(&self) -> &NodeProps {
        match self {
            Self::Row { props, .. }
            | Self::Column { props, .. }
            | Self::Stack { props, .. }
            | Self::Block { props, .. } => props,
        }
    }

    /// Returns mutable shared properties on this node.
    pub fn props_mut(&mut self) -> &mut NodeProps {
        match self {
            Self::Row { props, .. }
            | Self::Column { props, .. }
            | Self::Stack { props, .. }
            | Self::Block { props, .. } => props,
        }
    }

    /// Returns the optional node identifier.
    pub fn id(&self) -> Option<&str> {
        self.props().id.as_deref()
    }

    /// Finds this node or a descendant whose `id` equals `target`.
    pub fn find_by_id(&self, target: &str) -> Option<&Self> {
        if self.id() == Some(target) {
            return Some(self);
        }
        match self {
            Self::Row { children, .. } | Self::Column { children, .. } => {
                children.iter().find_map(|c| c.find_by_id(target))
            }
            Self::Stack {
                header, children, ..
            } => header
                .as_deref()
                .and_then(|h| h.find_by_id(target))
                .or_else(|| children.iter().find_map(|c| c.find_by_id(target))),
            Self::Block { .. } => None,
        }
    }

    /// Mutable variant of [`Self::find_by_id`].
    pub fn find_by_id_mut(&mut self, target: &str) -> Option<&mut Self> {
        if self.id() == Some(target) {
            return Some(self);
        }
        match self {
            Self::Row { children, .. } | Self::Column { children, .. } => {
                children.iter_mut().find_map(|c| c.find_by_id_mut(target))
            }
            Self::Stack {
                header, children, ..
            } => header
                .as_deref_mut()
                .and_then(|h| h.find_by_id_mut(target))
                .or_else(|| children.iter_mut().find_map(|c| c.find_by_id_mut(target))),
            Self::Block { .. } => None,
        }
    }
}

/// Floating overlay/drawer panel anchored to a viewport edge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FloatingNode {
    pub id: String,
    pub content: BlockContent,
    pub edge: FloatingEdge,
    #[serde(default)]
    pub align: FloatingAlign,
    #[serde(default)]
    pub peek: Option<f32>,
    #[serde(default)]
    pub hidden: bool,
}

/// Top-level Layout v2 document stored in `layouts/<name>.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutTree {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub titlebar: TitlebarMode,
    #[serde(default)]
    pub traffic_lights: Option<[f32; 2]>,
    #[serde(default)]
    pub window_blur: Option<bool>,
    #[serde(default)]
    pub toast_mod: Option<String>,
    #[serde(default)]
    pub context_menu_mod: Option<String>,
    #[serde(default)]
    pub mini_player_mod: Option<String>,
    #[serde(default)]
    pub mini_player_size: Option<[f32; 2]>,
    #[serde(default)]
    pub preview: Option<String>,
    pub root: LayoutNodeV2,
    #[serde(default)]
    pub floating: Vec<FloatingNode>,
}

impl Default for LayoutTree {
    fn default() -> Self {
        studio_reference_layout_v2()
    }
}

impl LayoutTree {
    /// Validates slugs and numeric constraints and clamps node sizes to `[min, max]`.
    ///
    /// # Errors
    /// Returns an error if slugs are invalid or dimensions are non-finite or non-positive.
    pub fn validate_and_normalize(&mut self) -> Result<()> {
        validate_tree(self)
    }

    /// Replaces `BlockContent` on any node or floating entry whose `id` is in `overrides`.
    pub fn apply_slot_overrides(&mut self, overrides: &BTreeMap<String, BlockContent>) {
        if overrides.is_empty() {
            return;
        }
        apply_node_overrides(&mut self.root, overrides);
        for f in &mut self.floating {
            if let Some(replacement) = overrides.get(&f.id) {
                f.content = replacement.clone();
            }
        }
    }

    /// Returns `true` when at least one non-hidden block mounts `stage` or `settings`.
    pub fn has_stage_or_settings(&self) -> bool {
        node_has_stage_or_settings(&self.root)
            || self
                .floating
                .iter()
                .any(|f| !f.hidden && is_stage_or_settings(&f.content))
    }

    /// Returns all mod names explicitly mounted in `root` or `floating`.
    pub fn mounted_mod_names(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        collect_node_mods(&self.root, &mut out);
        for f in &self.floating {
            if let BlockContent::Mod { mod_name, .. } = &f.content {
                out.insert(mod_name.clone());
            }
        }
        out
    }
}
