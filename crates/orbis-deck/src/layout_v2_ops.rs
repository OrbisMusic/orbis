use crate::config_home::valid_slug;
use crate::layout_v2::{FloatingNode, LayoutNodeV2, LayoutTree};
use crate::layout_v2_types::{
    BlockContent, NativeSlot, NodeProps, NodeSize, StackActive, TitlebarMode,
};
use anyhow::{Result, bail};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn validate_tree(tree: &mut LayoutTree) -> Result<()> {
    if !tree.id.is_empty() && !valid_slug(&tree.id) {
        bail!("invalid layout id {:?}", tree.id);
    }
    for slug in [
        &tree.toast_mod,
        &tree.context_menu_mod,
        &tree.mini_player_mod,
    ]
    .into_iter()
    .flatten()
    {
        if !valid_slug(slug) {
            bail!("invalid mod slug {slug:?} in layout root");
        }
    }
    if let Some([w, h]) = tree.mini_player_size
        && (!w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0)
    {
        bail!("invalid mini_player_size [{w}, {h}]");
    }
    walk_mut(&mut tree.root, &mut |node| {
        validate_props(node.props_mut())?;
        if let LayoutNodeV2::Block {
            content: BlockContent::Mod { mod_name, .. },
            ..
        } = node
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
    for v in [props.min, props.max, props.gap, props.radius]
        .into_iter()
        .flatten()
    {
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
            NodeSize::Px { px } if px.is_finite() && px > 0.0 => NodeSize::Px {
                px: px.clamp(min, max),
            },
            NodeSize::Weight { weight } if weight.is_finite() && weight > 0.0 => {
                NodeSize::Weight { weight }
            }
            _ => bail!("invalid non-positive or non-finite node size"),
        });
    }
    Ok(())
}

fn walk_mut(
    node: &mut LayoutNodeV2,
    visit: &mut impl FnMut(&mut LayoutNodeV2) -> Result<()>,
) -> Result<()> {
    visit(node)?;
    match node {
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            for c in children {
                walk_mut(c, visit)?;
            }
        }
        LayoutNodeV2::Stack {
            header, children, ..
        } => {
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

pub(crate) fn apply_node_overrides(
    node: &mut LayoutNodeV2,
    overrides: &BTreeMap<String, BlockContent>,
) {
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
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            children.iter().any(node_has_stage_or_settings)
        }
        LayoutNodeV2::Stack {
            active,
            header,
            children,
            ..
        } => {
            header.as_deref().is_some_and(node_has_stage_or_settings)
                || active_stack_child(active.as_ref(), children)
                    .is_some_and(node_has_stage_or_settings)
        }
    }
}

fn active_stack_child<'a>(
    active: Option<&StackActive>,
    children: &'a [LayoutNodeV2],
) -> Option<&'a LayoutNodeV2> {
    match active {
        Some(StackActive::Index(idx)) => children.get(*idx),
        Some(StackActive::Id(id)) => children.iter().find(|c| c.id() == Some(id.as_str())),
        None => children
            .iter()
            .find(|c| !c.props().hidden)
            .or_else(|| children.first()),
    }
}

pub(crate) fn is_stage_or_settings(content: &BlockContent) -> bool {
    matches!(
        content,
        BlockContent::Native {
            native: NativeSlot::Stage | NativeSlot::Settings
        }
    )
}

pub(crate) fn collect_node_mods(node: &LayoutNodeV2, out: &mut BTreeSet<String>) {
    let mut copy = node.clone();
    let _ = walk_mut(&mut copy, &mut |n| {
        if let LayoutNodeV2::Block {
            content: BlockContent::Mod { mod_name, .. },
            ..
        } = n
        {
            out.insert(mod_name.clone());
        }
        Ok(())
    });
}

/// Built-in safe `studio-reference` Layout v2 fallback.
pub fn studio_reference_layout_v2() -> LayoutTree {
    let np = |id: &str, size| NodeProps {
        id: Some(id.into()),
        size,
        ..NodeProps::default()
    };
    let blk = |id, native, size| LayoutNodeV2::Block {
        props: np(id, size),
        content: BlockContent::Native { native },
    };
    let px = |v| Some(NodeSize::Px { px: v });
    let wt = |v| Some(NodeSize::Weight { weight: v });
    let ws = LayoutNodeV2::Row {
        props: np("workspace", wt(1.0)),
        children: vec![
            blk("sidebar", NativeSlot::Sidebar, px(248.0)),
            blk("stage", NativeSlot::Stage, wt(1.0)),
        ],
    };
    LayoutTree {
        id: "studio-reference".into(),
        name: "Studio Reference".into(),
        titlebar: TitlebarMode::System,
        traffic_lights: None,
        window_blur: None,
        toast_mod: None,
        context_menu_mod: None,
        mini_player_mod: None,
        mini_player_size: None,
        preview: None,
        root: LayoutNodeV2::Column {
            props: np("root", None),
            children: vec![
                blk("titlebar", NativeSlot::Titlebar, px(38.0)),
                ws,
                blk("player-bar", NativeSlot::PlayerBar, px(84.0)),
            ],
        },
        floating: Vec::new(),
    }
}
