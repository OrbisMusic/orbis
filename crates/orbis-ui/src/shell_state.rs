//! Retained Layout v2 workspace + `ShellRuntime` mounts owned by `OrbisApp`.

use gpui::ScrollHandle;
use orbis_control::TokioRuntimeHost;
use orbis_deck::{
    BlockContent, ComposedWorkspace, LayoutNodeV2, ModManifest, OrbisHome, UserSettings,
    load_mod_manifest, load_settings_or_last_good, resolve_home_dir, resolve_workspace,
};
use orbis_shell::{CapabilityEnforcer, ModMountSpec, OrbisHostSnapshot, ShellRuntime, UiNodeSpec};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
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

pub struct ShellHostState {
    pub workspace: ComposedWorkspace,
    /// `Some` only when the user has a config home with `settings.json`.
    pub home: Option<OrbisHome>,
    pub zoom: f32,
    runtime: Option<ShellRuntime>,
    keys: Vec<String>,
    pub trees: HashMap<String, UiNodeSpec>,
    pub scroll: RefCell<HashMap<String, ScrollHandle>>,
    pub started: Instant,
    pub drag: Option<DividerDrag>,
    pub mini_fallback: bool,
    pub(crate) traffic_lights: Option<bool>,
}

impl ShellHostState {
    /// One-shot load of the user workspace; built-in `studio-reference` when no `settings.json`.
    pub fn load(is_light: bool) -> Self {
        let root = resolve_home_dir();
        let home = root
            .join("settings.json")
            .is_file()
            .then(|| OrbisHome::open(root).ok())
            .flatten();
        let Some(home) = home else {
            return Self::with(ComposedWorkspace::studio_reference(is_light), None, 1.0);
        };
        let settings = load_settings_or_last_good(&home, &UserSettings::default());
        let ws = resolve_workspace(&home, &settings, is_light, &installed_mods(&home), None);
        let mut st = Self::with(ws, Some(home.clone()), settings.zoom);
        let specs = mount_specs(&st.workspace);
        if !specs.is_empty() {
            let enforcer = Arc::new(CapabilityEnforcer::new(home.clone()));
            let tokio = TokioRuntimeHost::start().ok().map(Arc::new);
            let mut rt = ShellRuntime::with_tokio(home, enforcer, tokio, settings);
            rt.sync_mounts(&specs, &OrbisHostSnapshot::default());
            st.keys = specs.into_iter().map(|m| m.mount_key).collect();
            st.runtime = Some(rt);
        }
        st
    }

    fn with(workspace: ComposedWorkspace, home: Option<OrbisHome>, zoom: f32) -> Self {
        Self {
            workspace,
            home,
            zoom,
            runtime: None,
            keys: Vec::new(),
            trees: HashMap::new(),
            scroll: RefCell::new(HashMap::new()),
            started: Instant::now(),
            drag: None,
            mini_fallback: false,
            traffic_lights: None,
        }
    }

    /// Re-renders dirty mod views into `trees` (QuickJS only runs on dirty/revision change).
    pub fn render_trees(&mut self, snap: &OrbisHostSnapshot) {
        let Some(rt) = self.runtime.as_mut() else {
            return;
        };
        for key in &self.keys {
            self.trees
                .insert(key.clone(), rt.render_block(key, snap).clone());
        }
    }

    pub(crate) fn runtime_mut(&mut self) -> Option<&mut ShellRuntime> {
        self.runtime.as_mut()
    }

    pub fn mount_error(&self, key: &str) -> Option<&str> {
        self.runtime.as_ref().and_then(|rt| rt.mount_error(key))
    }

    pub fn has_live_motion(&self) -> bool {
        self.runtime
            .as_ref()
            .is_some_and(ShellRuntime::has_live_motion)
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    pub fn scroll_handle(&self, key: &str) -> ScrollHandle {
        self.scroll
            .borrow_mut()
            .entry(key.to_string())
            .or_default()
            .clone()
    }
}

/// Every mod mount required by `ws`: layout blocks, floating nodes, auto-docks, Mini Player.
pub fn mount_specs(ws: &ComposedWorkspace) -> Vec<ModMountSpec> {
    let spec = |key: String, name: &str, props: &Value| ModMountSpec {
        mount_key: key,
        mod_name: name.to_string(),
        props: props.clone(),
    };
    let mut out = Vec::new();
    visit_nodes(&ws.layout.root, &mut |node| {
        if let LayoutNodeV2::Block {
            props,
            content: BlockContent::Mod { mod_name, props: p },
        } = node
        {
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
        LayoutNodeV2::Stack {
            header, children, ..
        } => {
            if let Some(h) = header {
                visit_nodes(h, f);
            }
            children.iter().for_each(|c| visit_nodes(c, f));
        }
        LayoutNodeV2::Block { .. } => {}
    }
}

fn installed_mods(home: &OrbisHome) -> BTreeMap<String, ModManifest> {
    let Ok(dir) = std::fs::read_dir(&home.paths().mods) else {
        return BTreeMap::new();
    };
    dir.flatten()
        .filter_map(|e| load_mod_manifest(&e.path()).ok())
        .map(|m| (m.name.clone(), m))
        .collect()
}
