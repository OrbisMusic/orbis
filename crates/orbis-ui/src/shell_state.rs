//! Retained Layout v2 workspace + `ShellRuntime` mounts owned by `OrbisApp`.

use crate::frame_loop::tree_motion;
use gpui::ScrollHandle;
use orbis_deck::{
    BlockContent, ComposedWorkspace, HomeChangeKind, HomeHotWatcher, KeymapConfig, LayoutNodeV2, ModManifest, OrbisHome, UserSettings, load_mod_manifest,
};
use orbis_shell::{ModMountSpec, OrbisHostSnapshot, ShellRuntime, UiNodeSpec};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// Mount key of the optional Mini Player replacement mod.
pub const MINI_MOUNT_KEY: &str = "mini_player";

/// In-flight divider drag on a resizable Layout v2 node.
#[derive(Debug, Clone)]
pub struct DividerDrag {
    pub node_id: String,
    pub vertical: bool,
    pub origin: f32,
    pub start: f32,
    /// Leading-edge divider of a trailing panel: dragging toward the panel grows it.
    pub invert: bool,
}

/// Mod text input currently receiving keystrokes (the root view keeps GPUI focus).
#[derive(Debug, Clone)]
pub struct FocusedInput {
    pub key: String,
    pub state_id: String,
    pub buf: String,
    pub key_down: Option<u32>,
}

/// Window-level mod listener: (mount key, event name, handler id).
pub type WindowListener = (String, &'static str, u32);

pub struct ShellHostState {
    pub workspace: ComposedWorkspace,
    /// `Some` once the config home is opened (startup sync creates `settings.json`).
    pub home: Option<OrbisHome>,
    pub zoom: f32,
    pub settings: UserSettings,
    pub keymap: KeymapConfig,
    pub is_light: bool,
    pub(crate) runtime: Option<ShellRuntime>,
    pub(crate) mounts: Vec<ModMountSpec>,
    /// Mods opened via `mod.open` / `openOverlay`: (overlay id, mod name, props).
    pub overlays: Vec<(String, String, Value)>,
    pub trees: HashMap<String, UiNodeSpec>,
    /// A tree changed in the last `render_trees` (this root pass): views showing mod trees render uncached once.
    pub(crate) trees_changed: bool,
    pub listeners: Vec<WindowListener>,
    pub tree_anims: bool,
    pub tree_meters: bool,
    pub input: Option<FocusedInput>,
    pub focused_mod: Option<String>,
    pub viewport: (f32, f32),
    pub(crate) watcher: Option<HomeHotWatcher>,
    pub(crate) pending: Vec<HomeChangeKind>,
    pub(crate) reload_due: Option<Instant>,
    pub scroll: RefCell<HashMap<String, ScrollHandle>>,
    pub started: Instant,
    pub drag: Option<DividerDrag>,
    pub mini_fallback: bool,
    pub(crate) traffic_lights: Option<bool>,
    pub shared_rev: u64,
    pub(crate) snap_cache: Option<orbis_shell::OrbisHostSnapshot>,
    /// (tracks_rev, track count, liked_rev) the cached snapshot's library list was built for.
    pub(crate) snap_tracks_key: (u64, usize, u64),
}

impl ShellHostState {
    pub(crate) fn with(workspace: ComposedWorkspace, home: Option<OrbisHome>, is_light: bool) -> Self {
        Self {
            workspace,
            home,
            zoom: 1.0,
            settings: UserSettings::default(),
            keymap: KeymapConfig::default(),
            is_light,
            runtime: None,
            mounts: Vec::new(),
            overlays: Vec::new(),
            trees: HashMap::new(),
            trees_changed: false,
            listeners: Vec::new(),
            tree_anims: false,
            tree_meters: false,
            input: None,
            focused_mod: None,
            viewport: (0.0, 0.0),
            watcher: None,
            pending: Vec::new(),
            reload_due: None,
            scroll: RefCell::new(HashMap::new()),
            started: Instant::now(),
            drag: None,
            mini_fallback: false,
            traffic_lights: None,
            shared_rev: 0,
            snap_cache: None,
            snap_tracks_key: (0, 0, 0),
        }
    }

    /// Re-renders dirty mod views into `trees` (QuickJS only runs on dirty/revision change); copies a tree only when it
    /// changed, and records whether any did in `trees_changed`.
    pub fn render_trees(&mut self, snap: &OrbisHostSnapshot) {
        self.trees_changed = false;
        let Some(rt) = self.runtime.as_mut() else {
            return;
        };
        self.listeners.clear();
        (self.tree_anims, self.tree_meters) = (false, false);
        for m in &self.mounts {
            let tree = rt.render_block(&m.mount_key, snap);
            if self.trees.get(&m.mount_key) != Some(tree) {
                self.trees.insert(m.mount_key.clone(), tree.clone());
                self.trees_changed = true;
            }
            let (anims, meters) = tree_motion(tree);
            self.tree_anims |= anims;
            self.tree_meters |= meters;
            collect_listeners(&m.mount_key, tree, &mut self.listeners);
        }
    }

    /// Mod name mounted at `key`, if any.
    pub fn mod_name_of(&self, key: &str) -> Option<&str> {
        self.mounts.iter().find(|m| m.mount_key == key).map(|m| m.mod_name.as_str())
    }

    pub fn has_pending_work(&self) -> bool {
        self.runtime.as_ref().is_some_and(ShellRuntime::has_pending_work)
    }

    pub(crate) fn runtime_mut(&mut self) -> Option<&mut ShellRuntime> {
        self.runtime.as_mut()
    }

    pub fn mount_error(&self, key: &str) -> Option<&str> {
        self.runtime.as_ref().and_then(|rt| rt.mount_error(key))
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    pub fn scroll_handle(&self, key: &str) -> ScrollHandle {
        self.scroll.borrow_mut().entry(key.to_string()).or_default().clone()
    }
}

/// Every mod mount required by `ws`: layout blocks, floating nodes, auto-docks, Mini Player.
pub fn mount_specs(ws: &ComposedWorkspace) -> Vec<ModMountSpec> {
    let spec = |key: String, name: &str, props: &Value| ModMountSpec { mount_key: key, mod_name: name.to_string(), props: props.clone() };
    let mut out = Vec::new();
    visit_nodes(&ws.layout.root, &mut |node| {
        if let LayoutNodeV2::Block { props, content: BlockContent::Mod { mod_name, props: p } } = node {
            out.push(spec(block_key(props.id.as_deref(), mod_name), mod_name, p));
        }
    });
    for f in &ws.layout.floating {
        if let BlockContent::Mod { mod_name, props } = &f.content {
            out.push(spec(format!("float:{}", f.id), mod_name, props));
        }
    }
    for (_, name) in &ws.auto_docked {
        out.push(spec(format!("dock:{name}"), name, &json!({})));
    }
    if let Some(mp) = &ws.theme.mini_player {
        out.push(spec(MINI_MOUNT_KEY.into(), &mp.mod_name, &mp.props));
    }
    out
}

/// shortcut: blocks without an `id` that mount the same mod share one VM; add ids to split them.
pub fn block_key(id: Option<&str>, mod_name: &str) -> String {
    format!("block:{}", id.unwrap_or(mod_name))
}

/// Visits `node` and all descendants (stack headers included, hidden nodes too).
pub fn visit_nodes<'a>(node: &'a LayoutNodeV2, f: &mut impl FnMut(&'a LayoutNodeV2)) {
    f(node);
    match node {
        LayoutNodeV2::Row { children, .. } | LayoutNodeV2::Column { children, .. } => {
            children.iter().for_each(|c| visit_nodes(c, f));
        }
        LayoutNodeV2::Stack { header, children, .. } => {
            if let Some(h) = header {
                visit_nodes(h, f);
            }
            children.iter().for_each(|c| visit_nodes(c, f));
        }
        LayoutNodeV2::Block { .. } => {}
    }
}

fn collect_listeners(key: &str, node: &UiNodeSpec, out: &mut Vec<WindowListener>) {
    let ev = &node.events;
    for (name, id) in
        [("window_mouse_move", ev.window_mouse_move), ("window_mouse_up", ev.window_mouse_up), ("size_change", ev.size_change), ("key_down", ev.key_down)]
    {
        if let Some(id) = id {
            out.push((key.to_string(), name, id));
        }
    }
    node.children.iter().for_each(|c| collect_listeners(key, c, out));
}

pub(crate) fn installed_mods(home: &OrbisHome) -> BTreeMap<String, ModManifest> {
    let Ok(dir) = std::fs::read_dir(&home.paths().mods) else {
        return BTreeMap::new();
    };
    dir.flatten().filter_map(|e| load_mod_manifest(&e.path()).ok()).map(|m| (m.name.clone(), m)).collect()
}
