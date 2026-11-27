use crate::config_home::{OrbisHome, valid_slug, write_atomic};
use crate::layout_v2::{LayoutNodeV2, LayoutTree};
use crate::layout_v2_types::{FloatingAlign, FloatingEdge, NodeSize, StackActive};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;

/// Persisted edge/alignment snap position for a [`crate::layout_v2::FloatingNode`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FloatingSnap {
    pub edge: FloatingEdge,
    #[serde(default)]
    pub align: FloatingAlign,
    #[serde(default)]
    pub offset: Option<f32>,
}

/// Recorded baseline values from when click overrides were captured, so unedited fields survive.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LayoutClickBaseline {
    pub sizes: BTreeMap<String, f32>,
    pub hidden: BTreeMap<String, bool>,
    pub stack_active: BTreeMap<String, Option<StackActive>>,
    pub floating_positions: BTreeMap<String, FloatingSnap>,
}

impl LayoutClickBaseline {
    fn is_empty(&self) -> bool {
        self.sizes.is_empty()
            && self.hidden.is_empty()
            && self.stack_active.is_empty()
            && self.floating_positions.is_empty()
    }
}

/// User interactive click overrides persisted in `layouts/.state/<name>.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LayoutClickState {
    pub source_hash: String,
    pub sizes: BTreeMap<String, f32>,
    pub hidden: BTreeMap<String, bool>,
    pub stack_active: BTreeMap<String, StackActive>,
    pub floating_positions: BTreeMap<String, FloatingSnap>,
    #[serde(skip_serializing_if = "LayoutClickBaseline::is_empty")]
    pub baseline: LayoutClickBaseline,
}

impl LayoutClickState {
    /// Captures current node values from `tree` as the baseline for all recorded click keys.
    pub fn capture_baseline(&mut self, tree: &LayoutTree) {
        self.baseline = LayoutClickBaseline::default();
        for id in self.sizes.keys() {
            if let Some(node) = tree.root.find_by_id(id)
                && let Some(val) = node.props().size.map(node_size_value)
            {
                self.baseline.sizes.insert(id.clone(), val);
            }
        }
        for id in self.hidden.keys() {
            if let Some(node) = tree.root.find_by_id(id) {
                self.baseline.hidden.insert(id.clone(), node.props().hidden);
            } else if let Some(f) = tree.floating.iter().find(|f| f.id == *id) {
                self.baseline.hidden.insert(id.clone(), f.hidden);
            }
        }
        for id in self.stack_active.keys() {
            if let Some(LayoutNodeV2::Stack { active, .. }) = tree.root.find_by_id(id) {
                self.baseline
                    .stack_active
                    .insert(id.clone(), active.clone());
            }
        }
        for id in self.floating_positions.keys() {
            if let Some(f) = tree.floating.iter().find(|f| f.id == *id) {
                self.baseline.floating_positions.insert(
                    id.clone(),
                    FloatingSnap {
                        edge: f.edge,
                        align: f.align,
                        offset: None,
                    },
                );
            }
        }
    }

    /// Merges click overrides onto `tree`, ignoring stale entries when `current_hash` changed.
    pub fn apply_to_tree(&self, tree: &mut LayoutTree, current_hash: &str) {
        let hash_matches = !self.source_hash.is_empty() && self.source_hash == current_hash;
        for (id, &val) in &self.sizes {
            if !val.is_finite() || val <= 0.0 {
                continue;
            }
            if let Some(node) = tree.root.find_by_id_mut(id) {
                let allow = hash_matches
                    || match (self.baseline.sizes.get(id), node.props().size) {
                        (Some(&b), Some(sz)) => (node_size_value(sz) - b).abs() < f32::EPSILON,
                        _ => false,
                    };
                if allow {
                    apply_node_size(node, val);
                }
            }
        }
        for (id, &hid) in &self.hidden {
            if let Some(node) = tree.root.find_by_id_mut(id) {
                let allow =
                    hash_matches || self.baseline.hidden.get(id) == Some(&node.props().hidden);
                if allow {
                    node.props_mut().hidden = hid;
                }
            } else if let Some(f) = tree.floating.iter_mut().find(|f| f.id == *id) {
                let allow = hash_matches || self.baseline.hidden.get(id) == Some(&f.hidden);
                if allow {
                    f.hidden = hid;
                }
            }
        }
        for (id, next_active) in &self.stack_active {
            if let Some(LayoutNodeV2::Stack {
                active, children, ..
            }) = tree.root.find_by_id_mut(id)
            {
                let allow = hash_matches
                    || self
                        .baseline
                        .stack_active
                        .get(id)
                        .is_some_and(|b| b == active);
                if allow && stack_target_exists(children, next_active) {
                    *active = Some(next_active.clone());
                }
            }
        }
        for (id, snap) in &self.floating_positions {
            if let Some(f) = tree.floating.iter_mut().find(|n| n.id == *id) {
                let cur = FloatingSnap {
                    edge: f.edge,
                    align: f.align,
                    offset: None,
                };
                let allow = hash_matches
                    || self
                        .baseline
                        .floating_positions
                        .get(id)
                        .is_some_and(|b| b.edge == cur.edge && b.align == cur.align);
                if allow {
                    f.edge = snap.edge;
                    f.align = snap.align;
                }
            }
        }
    }
}

/// Loads `layouts/.state/<layout_name>.json` if present and valid.
pub fn load_layout_click_state(home: &OrbisHome, layout_name: &str) -> Option<LayoutClickState> {
    if !valid_slug(layout_name) {
        return None;
    }
    let path = home
        .paths()
        .layout_state
        .join(format!("{layout_name}.json"));
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Atomically persists click overrides to `layouts/.state/<layout_name>.json`.
///
/// # Errors
/// Returns an error if `layout_name` is not a valid slug or serialization/write fails.
pub fn save_layout_click_state(
    home: &OrbisHome,
    layout_name: &str,
    state: &LayoutClickState,
) -> Result<()> {
    if !valid_slug(layout_name) {
        bail!("invalid layout slug {layout_name:?} for click state");
    }
    let path = home
        .paths()
        .layout_state
        .join(format!("{layout_name}.json"));
    let bytes = serde_json::to_vec_pretty(state).context("serialize layout click state")?;
    write_atomic(&path, &bytes)
}

fn node_size_value(size: NodeSize) -> f32 {
    match size {
        NodeSize::Px { px } | NodeSize::Weight { weight: px } => px,
    }
}

fn apply_node_size(node: &mut LayoutNodeV2, raw: f32) {
    let props = node.props_mut();
    let min = props.min.unwrap_or(0.0).max(0.0);
    let max = props.max.unwrap_or(f32::MAX).max(min);
    props.size = Some(NodeSize::Px {
        px: raw.clamp(min, max),
    });
}

fn stack_target_exists(children: &[LayoutNodeV2], target: &StackActive) -> bool {
    match target {
        StackActive::Index(idx) => *idx < children.len(),
        StackActive::Id(id) => children.iter().any(|c| c.id() == Some(id.as_str())),
    }
}
