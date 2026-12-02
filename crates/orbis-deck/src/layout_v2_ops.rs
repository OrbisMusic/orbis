use crate::config_home::valid_slug;
use crate::error::{Error, Result, bail};
use crate::layout_v2::{FloatingNode, LayoutNodeV2, LayoutTree};
use crate::layout_v2_types::{BlockContent, NativeSlot, NodeProps, NodeSize, StackActive, TitlebarMode};
use std::collections::{BTreeMap, BTreeSet};

/// Largest layout file read from disk (`64 KiB`).
pub const MAX_LAYOUT_BYTES: usize = 64 * 1024;
/// Most nodes (tree + floating) one layout may declare; every node is laid out each frame.
pub const MAX_LAYOUT_NODES: usize = 1024;

pub(crate) fn validate_tree(tree: &mut LayoutTree) -> Result<()> {
    if !tree.id.is_empty() && !valid_slug(&tree.id) {
        bail!("invalid layout id {:?}", tree.id);
    }
    for slug in [&tree.toast_mod, &tree.context_menu_mod, &tree.mini_player_mod].into_iter().flatten() {
        if !valid_slug(slug) {
            bail!("invalid mod slug {slug:?} in layout root");
        }
    }
    if let Some([w, h]) = tree.mini_player_size
        && (!w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0)
    {
        bail!("invalid mini_player_size [{w}, {h}]");
    }
    let mut nodes = tree.floating.len();
    walk_mut(&mut tree.root, &mut |node| {
        nodes += 1;
        if nodes > MAX_LAYOUT_NODES {
            bail!("layout has more than {MAX_LAYOUT_NODES} nodes");
        }
        validate_props(node.props_mut())?;
        if let LayoutNodeV2::Block { content: BlockContent::Mod { mod_name, .. }, .. } = node
            && !valid_slug(mod_name)
        {
            bail!("invalid mod slug {mod_name:?} in layout block");
        }
        Ok(())
    })?;
    for f in &tree.floating {
        validate_floating(f)?;
    }
    Ok(())
}

fn validate_floating(f: &FloatingNode) -> Result<()> {
    if f.id.trim().is_empty() {
        bail!("floating node id cannot be empty");
    }
    if let BlockContent::Mod { mod_name, .. } = &f.content
        && !valid_slug(mod_name)
    {
        bail!("invalid mod slug {mod_name:?} in floating node {:?}", f.id);
    }
    if let Some(p) = f.peek
        && (!p.is_finite() || p < 0.0)
    {
        bail!("invalid peek {p} on floating node {:?}", f.id);
    }
    Ok(())
}

fn validate_props(props: &mut NodeProps) -> Result<()> {
    for v in [props.min, props.max, props.gap, props.radius].into_iter().flatten() {
        if !v.is_finite() || v < 0.0 {
            bail!("invalid negative or non-finite node prop {v}");
        }
    }
    if let (Some(min), Some(max)) = (props.min, props.max)
        && min > max
    {
        bail!("node min {min} exceeds max {max}");
    }
    if let Some(size) = props.size {
        let min = props.min.unwrap_or(0.0);
        let max = props.max.unwrap_or(f32::MAX);
        props.size = Some(match size {
            NodeSize::Px { px } if px.is_finite() && px > 0.0 => NodeSize::Px { px: px.clamp(min, max) },
            NodeSize::Weight { weight } if weight.is_finite() && weight > 0.0 => NodeSize::Weight { weight },
            _ => bail!("invalid non-positive or non-finite node size"),
        });
    }
    Ok(())
}

fn walk_mut(node: &mut LayoutNodeV2, visit: &mut impl FnMut(&mut LayoutNodeV2) -> Result<()>) -> Result<()> {
    visit(node)?;
    match node {
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            for c in children {
                walk_mut(c, visit)?;
            }
        }
        LayoutNodeV2::Stack { header, children, .. } => {
            if let Some(h) = header {
                walk_mut(h, visit)?;
            }
            for c in children {
                walk_mut(c, visit)?;
            }
        }
        LayoutNodeV2::Block { .. } => {}
    }
    Ok(())
}

pub(crate) fn apply_node_overrides(node: &mut LayoutNodeV2, overrides: &BTreeMap<String, BlockContent>) {
    let _ = walk_mut(node, &mut |n| {
        if let LayoutNodeV2::Block { props, content } = n
            && let Some(id) = props.id.as_deref()
            && let Some(next) = overrides.get(id)
        {
            *content = next.clone();
        }
        Ok(())
    });
}

pub(crate) fn node_has_stage_or_settings(node: &LayoutNodeV2) -> bool {
    if node.props().hidden {
        return false;
    }
    match node {
        LayoutNodeV2::Block { content, .. } => is_stage_or_settings(content),
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => children.iter().any(node_has_stage_or_settings),
        LayoutNodeV2::Stack { active, header, children, .. } => {
            header.as_deref().is_some_and(node_has_stage_or_settings) || active_stack_child(active.as_ref(), children).is_some_and(node_has_stage_or_settings)
        }
    }
}

fn active_stack_child<'a>(active: Option<&StackActive>, children: &'a [LayoutNodeV2]) -> Option<&'a LayoutNodeV2> {
    match active {
        Some(StackActive::Index(idx)) => children.get(*idx),
        Some(StackActive::Id(id)) => children.iter().find(|c| c.id() == Some(id.as_str())),
        None => children.iter().find(|c| !c.props().hidden).or_else(|| children.first()),
    }
}

pub(crate) fn is_stage_or_settings(content: &BlockContent) -> bool {
    matches!(content, BlockContent::Native { native: NativeSlot::Stage | NativeSlot::Settings })
}

pub(crate) fn collect_node_mods(node: &LayoutNodeV2, out: &mut BTreeSet<String>) {
    let mut copy = node.clone();
    let _ = walk_mut(&mut copy, &mut |n| {
        if let LayoutNodeV2::Block { content: BlockContent::Mod { mod_name, .. }, .. } = n {
            out.insert(mod_name.clone());
        }
        Ok(())
    });
}

/// Built-in safe `studio-reference` Layout v2 fallback, parsed from the shipped `defaults/` file.
pub fn studio_reference_layout_v2() -> LayoutTree {
    let bytes = crate::shipped_catalog::shipped_bytes("layouts/studio-reference.json");
    // `shipped_layout_parses` proves the shipped file parses; a lone stage keeps the app usable if it ever did not.
    parse_shipped_layout(bytes.unwrap_or_default()).unwrap_or_else(|_| LayoutTree {
        id: "studio-reference".into(),
        name: "Default".into(),
        titlebar: TitlebarMode::default(),
        traffic_lights: None,
        window_blur: None,
        toast_mod: None,
        context_menu_mod: None,
        mini_player_mod: None,
        mini_player_size: None,
        preview: None,
        root: LayoutNodeV2::Block { props: NodeProps::default(), content: BlockContent::Native { native: NativeSlot::Stage } },
        floating: Vec::new(),
    })
}

fn parse_shipped_layout(bytes: &[u8]) -> Result<LayoutTree> {
    serde_json::from_slice(bytes).map_err(Error::ShippedLayout)
}

#[cfg(test)]
mod tests {
    use super::{Error, parse_shipped_layout};

    #[test]
    fn shipped_layout_parses() {
        let bytes = crate::shipped_catalog::shipped_bytes("layouts/studio-reference.json").unwrap_or_default();
        assert!(parse_shipped_layout(bytes).is_ok());
        assert!(matches!(parse_shipped_layout(b"{"), Err(Error::ShippedLayout(_))));
    }
}
