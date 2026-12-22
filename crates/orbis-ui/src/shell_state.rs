//! Retained Layout v2 workspace + the `orbis-shell` thread's mod mounts owned by `OrbisApp`.

use crate::shell_motion::Motion;
use crate::shell_tree::DrawnTrees;
use gpui::{Bounds, Pixels, Point, ScrollHandle, SharedString};
use orbis_deck::{
    BlockContent, ComposedWorkspace, HomeChangeKind, HomeHotWatcher, KeymapConfig, LayoutNodeV2, ModManifest, OrbisHome, UserSettings, load_mod_manifest,
};
use orbis_shell::{LibraryReader, ModMountSpec, ShellThread, UiNodeSpec};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "shell_replies.rs"]
mod replies;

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

/// A press on a mod's `on_drag` element: that element hears the pointer until it is let go.
#[derive(Debug, Clone)]
pub(crate) struct Capture {
    /// The element's id and its mod's mount key.
    pub place: SharedString,
    pub key: String,
    pub handler: u32,
    pub bounds: Bounds<Pixels>,
    pub from: Point<Pixels>,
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
    /// The thread running every mod's QuickJS VM; started with the first mod.
    pub(crate) runtime: Option<ShellThread>,
    pub(crate) mounts: Vec<ModMountSpec>,
    /// Mods opened via `mod.open` / `openOverlay`: (overlay id, mod name, props).
    pub overlays: Vec<(String, String, Value)>,
    /// The last tree the shell thread sent per mount; drawn until a newer one lands.
    pub trees: HashMap<String, Arc<UiNodeSpec>>,
    /// Mount or runtime error per mount, as the shell thread last reported it.
    pub(crate) errors: HashMap<String, String>,
    /// Revision of the last host snapshot sent to the shell thread.
    pub(crate) sent_rev: Option<u64>,
    pub listeners: Vec<WindowListener>,
    pub tree_anims: bool,
    pub tree_meters: bool,
    /// Mounts whose tree moves with the clock or the music.
    pub(crate) lively: HashSet<String>,
    /// The transitions of each mount.
    pub(crate) motion: HashMap<String, Motion>,
    pub(crate) drawn: DrawnTrees,
    pub(crate) capture: Option<Capture>,
    /// What answers mods' `library()`.
    pub(crate) library: Option<LibraryReader>,
    pub input: Option<FocusedInput>,
    pub focused_mod: Option<String>,
    pub viewport: (f32, f32),
    pub(crate) watcher: Option<HomeHotWatcher>,
    pub(crate) pending: Vec<HomeChangeKind>,
    pub(crate) reload_due: Option<Instant>,
    pub scroll: RefCell<HashMap<String, ScrollHandle>>,
    pub started: Instant,
    pub drag: Option<DividerDrag>,
    pub(crate) traffic_lights: Option<bool>,
    pub shared_rev: u64,
    /// An element of a mod took the press under way, so the `window_drag` elements around it leave it alone.
    pub(crate) press_taken: bool,
    /// When a control of a mod was last pressed, until `take_press`.
    pub(crate) pressed_at: Option<Instant>,
    /// The levels mods last drew, and when (`fall_back`).
    levels: Cell<Option<([[f32; 2]; 2], Instant)>>,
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
            errors: HashMap::new(),
            sent_rev: None,
            listeners: Vec::new(),
            tree_anims: false,
            tree_meters: false,
            lively: HashSet::new(),
            motion: HashMap::new(),
            drawn: DrawnTrees::default(),
            capture: None,
            library: None,
            input: None,
            focused_mod: None,
            viewport: (0.0, 0.0),
            watcher: None,
            pending: Vec::new(),
            reload_due: None,
            scroll: RefCell::new(HashMap::new()),
            started: Instant::now(),
            drag: None,
            traffic_lights: None,
            shared_rev: 0,
            press_taken: false,
            pressed_at: None,
            levels: Cell::new(None),
            snap_cache: None,
            snap_tracks_key: (0, 0, 0),
        }
    }

    /// Mod name mounted at `key`, if any.
    pub fn mod_name_of(&self, key: &str) -> Option<&str> {
        self.mounts.iter().find(|m| m.mount_key == key).map(|m| m.mod_name.as_str())
    }

    pub fn mount_error(&self, key: &str) -> Option<&str> {
        self.errors.get(key).map(String::as_str)
    }

    /// Whether a control of a mod was pressed just now; each press counts once.
    pub(crate) fn take_press(&mut self) -> bool {
        self.pressed_at.take().is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    }

    /// The levels to draw: up at once, back over a few frames, like a needle or a cone on its spring.
    pub(crate) fn fall_back(&self, levels: [[f32; 2]; 2], now: Instant) -> [[f32; 2]; 2] {
        let mut out = levels;
        if let Some((last, at)) = self.levels.get() {
            // 0.86 a frame at 120 Hz, however often it is asked.
            let keep = 0.86_f32.powf(now.saturating_duration_since(at).as_secs_f32() * 120.0);
            out.iter_mut().flatten().zip(last.iter().flatten()).for_each(|(v, last)| *v = v.max(last * keep));
        }
        self.levels.set(Some((out, now)));
        out
    }

    /// Whether a transition of any mod is under way.
    pub(crate) fn in_transition(&self) -> bool {
        let now = self.elapsed_ms();
        self.motion.values().any(|m| m.is_moving(now))
    }

    /// Whether the mod at `key` looks different in the next frame without having sent a new tree.
    pub(crate) fn is_lively(&self, key: &str) -> bool {
        self.lively.contains(key) || self.motion.get(key).is_some_and(|m| m.is_moving(self.elapsed_ms()))
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    pub fn scroll_handle(&self, key: &str) -> ScrollHandle {
        self.scroll.borrow_mut().entry(key.to_string()).or_default().clone()
    }
}

/// Every mod mount required by `ws`: layout blocks, floating nodes, auto-docks.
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

pub(crate) fn installed_mods(home: &OrbisHome) -> BTreeMap<String, ModManifest> {
    let Ok(dir) = std::fs::read_dir(&home.paths().mods) else {
        return BTreeMap::new();
    };
    dir.flatten().filter_map(|e| load_mod_manifest(&e.path()).ok()).map(|m| (m.name.clone(), m)).collect()
}
