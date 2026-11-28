//! Pure Layout v2 host decisions: settings modal fallback, divider clamping and `.state/` persistence.

use crate::shell_state::ShellHostState;
use anyhow::{Context as _, Result};
use orbis_deck::{
    BlockContent, ComposedWorkspace, LayoutNodeV2, LayoutTree, NativeSlot, NodeSize, OrbisHome,
    load_layout_click_state, save_layout_click_state,
};

const MIN_PANEL_PX: f32 = 24.0;

/// `true` when the layout mounts neither `stage` nor `settings`, so Settings opens as a modal.
pub fn settings_as_modal(layout: &LayoutTree) -> bool {
    !layout.has_stage_or_settings()
}

/// Clamps a divider-dragged size (`start + delta`) to `[min, max]` (non-finite delta is ignored).
pub fn clamp_divider(start: f32, delta: f32, min: Option<f32>, max: Option<f32>) -> f32 {
    let lo = min.unwrap_or(MIN_PANEL_PX).max(0.0);
    let hi = max.unwrap_or(f32::MAX).max(lo);
    let raw = if delta.is_finite() {
        start + delta
    } else {
        start
    };
    raw.clamp(lo, hi)
}

/// Sets `node_id` to a clamped px size in `ws` and records it in `layouts/.state/<slug>.json`.
///
/// # Errors
/// Fails when `node_id` is not in the layout or the state file cannot be written.
pub fn persist_divider_size(
    home: &OrbisHome,
    ws: &mut ComposedWorkspace,
    node_id: &str,
    size: f32,
) -> Result<f32> {
    let v = set_node_px(ws, node_id, size).context("divider node not found in layout")?;
    let slug = &ws.layout_state_slug;
    let mut state = load_layout_click_state(home, slug).unwrap_or_default();
    state.sizes.insert(node_id.to_string(), v);
    state.source_hash = ws.layout_hash.clone();
    save_layout_click_state(home, slug, &state)?;
    Ok(v)
}

fn set_node_px(ws: &mut ComposedWorkspace, node_id: &str, size: f32) -> Option<f32> {
    let props = ws.layout.root.find_by_id_mut(node_id)?.props_mut();
    let v = clamp_divider(size, 0.0, props.min, props.max);
    props.size = Some(NodeSize::Px { px: v });
    Some(v)
}

/// `true` when a visible block in `node` mounts native `slot`.
pub fn tree_has_slot(node: &LayoutNodeV2, slot: NativeSlot) -> bool {
    if node.props().hidden {
        return false;
    }
    match node {
        LayoutNodeV2::Block { content, .. } => {
            matches!(content, BlockContent::Native { native } if *native == slot)
        }
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            children.iter().any(|c| tree_has_slot(c, slot))
        }
        LayoutNodeV2::Stack {
            header, children, ..
        } => {
            header.as_deref().is_some_and(|h| tree_has_slot(h, slot))
                || children.iter().any(|c| tree_has_slot(c, slot))
        }
    }
}

impl ShellHostState {
    /// Applies a live divider drag at pointer `pos` (window px); returns `true` when resized.
    pub fn drag_divider_to(&mut self, pos_x: f32, pos_y: f32) -> bool {
        let Some(d) = self.drag.clone() else {
            return false;
        };
        let pos = if d.vertical { pos_y } else { pos_x };
        let sign = if d.invert { -1.0 } else { 1.0 };
        let next = d.start + sign * (pos - d.origin) / self.zoom.max(0.1);
        set_node_px(&mut self.workspace, &d.node_id, next).is_some()
    }

    /// Ends a divider drag and persists the final size to `.state/` when a home exists.
    pub fn finish_divider(&mut self) -> bool {
        let Some(d) = self.drag.take() else {
            return false;
        };
        let size = self.workspace.layout.root.find_by_id(&d.node_id);
        if let (Some(home), Some(NodeSize::Px { px })) =
            (&self.home, size.and_then(|n| n.props().size))
        {
            let _ = persist_divider_size(home, &mut self.workspace, &d.node_id, px);
        }
        true
    }
}
