//! Mod trees made ready to draw: ids, colours and styles are worked out once per tree, not once per frame.

use crate::shell_canvas::Picture;
use crate::shell_style::apply_style;
use crate::theme::Palette;
use gpui::{CursorStyle, ScrollHandle, SharedString, StyleRefinement, Styled};
use orbis_deck::SemanticColors;
use orbis_shell::{UiNodeKind, UiNodeSpec};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Elements remembered between frames, over all mods.
const MAX_KEPT: usize = 4096;

/// The part of a [`UiNodeSpec`] that stays the same from frame to frame; `children` are in the node's order.
pub(crate) struct Drawn {
    pub id: SharedString,
    pub style: StyleRefinement,
    pub hover: Option<StyleRefinement>,
    pub active: Option<StyleRefinement>,
    /// A text's words, a button's label, an icon's path.
    pub text: SharedString,
    pub picture: Option<Rc<Picture>>,
    pub children: Vec<Drawn>,
}

/// What the UI remembers of one element from frame to frame.
#[derive(Default)]
pub(crate) struct Kept {
    /// Also knows the element's box, whether it scrolls or not.
    pub scroll: ScrollHandle,
    /// The row a long list is laid out from; `scroll` counts from there.
    pub base: Cell<usize>,
    /// The last `ScrollHandle.scrollTo` carried out.
    pub scrolled: Cell<u32>,
    /// The rows last asked of the mod, until they come.
    pub asked: Cell<Option<(usize, usize)>>,
    /// The size the mod was last told.
    pub size: Cell<Option<(f32, f32)>>,
}

struct Ready {
    tree: Arc<UiNodeSpec>,
    zoom: f32,
    colors: Rc<SemanticColors>,
    mono: SharedString,
    root: Rc<Drawn>,
}

#[derive(Default)]
pub(crate) struct DrawnTrees {
    ready: RefCell<HashMap<String, Ready>>,
    kept: RefCell<HashMap<SharedString, Rc<Kept>>>,
}

impl DrawnTrees {
    /// `tree`, the one mounted at `key`, ready to draw with these colours, zoom and fixed-width font.
    pub fn get(&self, key: &str, tree: &Arc<UiNodeSpec>, colors: &SemanticColors, mono: &SharedString, p: Palette) -> Rc<Drawn> {
        let mut ready = self.ready.borrow_mut();
        if let Some(r) = ready.get(key)
            && Arc::ptr_eq(&r.tree, tree)
            && r.zoom == p.m.zoom
            && *r.colors == *colors
            && r.mono == *mono
        {
            return Rc::clone(&r.root);
        }
        let colors = Rc::new(colors.clone());
        let root = Rc::new(prepare(tree, key, &mut String::from("0"), &colors, mono, p));
        ready.insert(key.to_owned(), Ready { tree: Arc::clone(tree), zoom: p.m.zoom, colors, mono: mono.clone(), root: Rc::clone(&root) });
        root
    }

    pub fn kept(&self, id: &SharedString) -> Rc<Kept> {
        let mut kept = self.kept.borrow_mut();
        if let Some(k) = kept.get(id) {
            return Rc::clone(k);
        }
        // shortcut: past the cap every list and scroll area starts at the top again; drop the oldest if a mod ever needs so many.
        if kept.len() >= MAX_KEPT {
            kept.clear();
        }
        Rc::clone(kept.entry(id.clone()).or_default())
    }

    /// Drops what belongs to mounts `keep` refuses.
    pub fn retain(&self, keep: impl Fn(&str) -> bool) {
        self.ready.borrow_mut().retain(|k, _| keep(k));
    }

    /// The mod at `key` starts anew: it has not been told the size of anything, nor asked for any rows.
    pub fn forget(&self, key: &str) {
        for (_, k) in self.kept.borrow().iter().filter(|(id, _)| id.strip_prefix(key).is_some_and(|rest| rest.starts_with(['#', '/', ':']))) {
            k.size.set(None);
            k.asked.set(None);
        }
    }
}

/// The element id of `node`, which is at `path` (`0.1.4`) in the tree mounted at `key`.
pub(crate) fn node_id(key: &str, node: &UiNodeSpec, path: &str) -> String {
    match &node.id {
        Some(id) => format!("{key}#{id}"),
        None => format!("{key}/{path}"),
    }
}

/// Calls `f` for each child of `node` with `path` extended to it.
pub(crate) fn each_child<'a>(node: &'a UiNodeSpec, path: &mut String, mut f: impl FnMut(&'a UiNodeSpec, &mut String)) {
    use std::fmt::Write;
    // A list's rows are numbered from its first row, so that a row keeps its id while the list scrolls.
    let first = if let UiNodeKind::VirtualList { first, .. } = node.kind { first } else { 0 };
    let len = path.len();
    for (i, child) in node.children.iter().enumerate() {
        let _ = write!(path, ".{}", first + i);
        f(child, path);
        path.truncate(len);
    }
}

fn prepare(node: &UiNodeSpec, key: &str, path: &mut String, colors: &Rc<SemanticColors>, mono: &SharedString, p: Palette) -> Drawn {
    let dress = |s| apply_style(StyleRefinement::default(), s, colors, mono, p);
    let mut style = dress(&node.style);
    style = match &node.kind {
        UiNodeKind::VFlex => style.flex().flex_col(),
        UiNodeKind::HFlex => style.flex().flex_row(),
        UiNodeKind::VirtualList { .. } => style.flex().flex_col(),
        UiNodeKind::Button { .. } if node.style.cursor.is_none() => style.cursor(CursorStyle::PointingHand),
        _ => style,
    };
    let mut children = Vec::with_capacity(node.children.len());
    let id = node_id(key, node, path).into();
    each_child(node, path, |child, path| children.push(prepare(child, key, path, colors, mono, p)));
    Drawn {
        id,
        style,
        hover: node.style.hover.as_deref().map(dress),
        active: node.style.active.as_deref().map(dress),
        text: match &node.kind {
            UiNodeKind::Text { value } => value.clone().into(),
            UiNodeKind::Button { label } => label.clone().unwrap_or_default().into(),
            UiNodeKind::Svg { path } => path.clone().into(),
            _ => SharedString::default(),
        },
        picture: if let UiNodeKind::Canvas { ops } = &node.kind { Some(Rc::new(Picture::new(ops.clone(), Rc::clone(colors)))) } else { None },
        children,
    }
}
