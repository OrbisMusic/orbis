//! Recursive Layout v2 host: row/column/stack/block, dividers, auto-docks, floating, takeover.

use crate::native_slots::{SlotSurface, classify_slot, render_native_slot};
pub use crate::shell_logic::{
    clamp_divider, persist_divider_size, settings_as_modal, tree_has_slot,
};
use crate::shell_materializer::{MatCtx, materialize_ui_node};
use crate::shell_overlays::{render_docks, render_floating, render_mod_overlays};
use crate::shell_state::{DividerDrag, block_key};
use crate::shell_style::{apply_node_box, color, flex_weight};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, CursorStyle, Div, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Styled, WindowControlArea, div, prelude::*,
};
use orbis_deck::{BlockContent, LayoutNodeV2, NodeSize, StackActive};
use orbis_types::MeterTapSnapshot;

pub(crate) struct HostCtx<'a> {
    pub app: &'a OrbisApp,
    pub p: Palette,
    pub meter: &'a MeterTapSnapshot,
}

/// Renders the whole window body from the composed Layout v2 workspace.
pub fn render_shell_window(
    app: &OrbisApp,
    p: Palette,
    meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    app.slot_views.borrow_mut().begin_frame();
    let h = HostCtx { app, p, meter };
    let ws = &app.shell.workspace;
    let main = render_node(&h, &ws.layout.root, None, cx)
        .unwrap_or_else(|| div().flex_1().bg(p.canvas).into_any_element());
    let main = div()
        .flex_1()
        .min_w(p.px(0.0))
        .min_h(p.px(0.0))
        .flex()
        .flex_col()
        .child(main);
    render_docks(&h, main, cx)
        .children(render_floating(&h, cx))
        .children(render_mod_overlays(&h, cx))
        .into_any_element()
}

pub(crate) fn render_content(
    h: &HostCtx,
    content: &BlockContent,
    key: &str,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    match content {
        BlockContent::Native { native } => h
            .app
            .slot_element(*native, h.p, cx)
            .or_else(|| render_native_slot(h.app, *native, h.p, h.meter, cx)),
        BlockContent::Mod { .. } => {
            let tree = h.app.shell.trees.get(key)?;
            let mc = MatCtx {
                app: h.app,
                p: h.p,
                meter: h.meter,
                key,
            };
            Some(materialize_ui_node(&mc, tree, "0", cx))
        }
    }
}

fn render_node(
    h: &HostCtx,
    node: &LayoutNodeV2,
    parent_row: Option<bool>,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let props = node.props();
    if props.hidden {
        return None;
    }
    let colors = &h.app.shell.workspace.theme.colors;
    let el = match node {
        LayoutNodeV2::Block { content, .. } => {
            if let BlockContent::Native { native } = content {
                match classify_slot(*native) {
                    SlotSurface::Overlay => return None,
                    SlotSurface::Chrome => {
                        if let Some(el) = h.app.slot_element(*native, h.p, cx) { return Some(el); }
                        return render_native_slot(h.app, *native, h.p, h.meter, cx);
                    }
                    _ => {}
                }
            }
            let key = match content {
                BlockContent::Mod { mod_name, .. } => block_key(props.id.as_deref(), mod_name),
                BlockContent::Native { .. } => String::new(),
            };
            div()
                .flex()
                .flex_col()
                .children(render_content(h, content, &key, cx))
        }
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            let row = matches!(node, LayoutNodeV2::Row { .. });
            let mut out = Vec::new();
            let last = children.len().saturating_sub(1);
            for (i, child) in children.iter().enumerate() {
                let Some(el) = render_node(h, child, Some(row), cx) else {
                    continue;
                };
                // A trailing resizable panel gets its divider on the leading edge.
                let lead = i == last && i > 0;
                let divider = child.props().resizable;
                if divider && lead {
                    out.extend(render_divider(h, child, row, true, cx));
                }
                out.push(el);
                if divider && !lead {
                    out.extend(render_divider(h, child, row, false, cx));
                }
            }
            let base = if row {
                div().flex().flex_row()
            } else {
                div().flex().flex_col()
            };
            base.children(out)
        }
        LayoutNodeV2::Stack {
            active,
            header,
            children,
            ..
        } => {
            let pick = match active {
                Some(StackActive::Index(i)) => children.get(*i),
                Some(StackActive::Id(id)) => children.iter().find(|c| c.id() == Some(id)),
                None => children.iter().find(|c| !c.props().hidden),
            };
            let head = header
                .as_deref()
                .and_then(|n| render_node(h, n, Some(false), cx));
            // The active child fills the stack so virtualized native pages get a real height.
            let body = pick.and_then(|n| render_node(h, n, None, cx));
            div().flex().flex_col().children(head).children(body)
        }
    };
    let mut el = size_in_parent(
        apply_node_box(el, props, colors, h.p),
        props,
        parent_row,
        h.p,
    );
    if props.window_drag {
        el = el.window_control_area(WindowControlArea::Drag);
    }
    Some(el.into_any_element())
}

fn size_in_parent(el: Div, n: &orbis_deck::NodeProps, row: Option<bool>, p: Palette) -> Div {
    let Some(row) = row else {
        return el.flex_1().w_full().min_h(p.px(0.0)).relative();
    };
    let el = match (n.size, row) {
        (Some(NodeSize::Px { px }), true) => el.w(p.px(px)).flex_shrink_0(),
        (Some(NodeSize::Px { px }), false) => el.h(p.px(px)).flex_shrink_0(),
        (Some(NodeSize::Weight { weight }), _) => flex_weight(el, weight),
        (None, _) => el,
    };
    let el = if row {
        el.min_w(p.px(0.0))
    } else {
        el.min_h(p.px(0.0))
    };
    match (n.min, n.max, row) {
        (min, max, true) => el
            .when_some(min, |e, v| e.min_w(p.px(v)))
            .when_some(max, |e, v| e.max_w(p.px(v))),
        (min, max, false) => el
            .when_some(min, |e, v| e.min_h(p.px(v)))
            .when_some(max, |e, v| e.max_h(p.px(v))),
    }
}

fn render_divider(
    h: &HostCtx,
    node: &LayoutNodeV2,
    row: bool,
    invert: bool,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let id = node.id()?.to_string();
    let Some(NodeSize::Px { px: start }) = node.props().size else {
        return None;
    };
    let colors = &h.app.shell.workspace.theme.colors;
    let spec = node.props().divider.clone().unwrap_or_default();
    let tint = |v: &Option<String>| v.as_deref().and_then(|c| color(c, colors));
    let base = color(&spec.color, colors).unwrap_or(h.p.hairline);
    let hover = tint(&spec.hover).unwrap_or(h.p.accent);
    let thick = h.p.px(if spec.width > 0.0 { spec.width } else { 4.0 });
    let el = div()
        .id(gpui::SharedString::from(format!("divider-{id}")))
        .flex_shrink_0()
        .bg(base)
        .hover(|s| s.bg(hover));
    let el = if row {
        el.w(thick).h_full().cursor(CursorStyle::ResizeLeftRight)
    } else {
        el.h(thick).w_full().cursor(CursorStyle::ResizeUpDown)
    };
    let listener = cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
        let pos = if row { ev.position.x } else { ev.position.y };
        this.shell.drag = Some(DividerDrag {
            node_id: id.clone(),
            vertical: !row,
            origin: f32::from(pos),
            start,
            invert,
        });
        cx.stop_propagation();
    });
    Some(
        el.on_mouse_down(MouseButton::Left, listener)
            .into_any_element(),
    )
}
