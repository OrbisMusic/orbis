//! Persistent per-mod QuickJS VM instance with heap cap, interrupt budgets, and retained `View`.

mod art;
mod state;

use crate::error::Result;
use crate::host_bridge::{HostBridgeState, ModVmServices, OrbisHostSnapshot};
use crate::module_loader::{ModModuleLoader, ModModuleResolver};
use crate::spec::{UiNodeKind, UiNodeSpec};
use crate::thread_cpu::thread_cpu;
use crate::vm_bindings::register_host_bindings;
use crate::vm_exec::{call_view_init, instantiate_view, js_err, run_with_budget};
use orbis_deck::ModManifest;
use rquickjs::function::This;
use rquickjs::{Context, Function, Module, Object, Persistent, Runtime, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Largest UI tree a mod render may return.
const MAX_UI_NODES: usize = 4_096;

/// Strict `32 MiB` QuickJS heap limit per mounted mod VM.
pub const SHELL_HEAP_LIMIT_BYTES: usize = 32 * 1024 * 1024;
/// Synchronous execution budget (`16ms`) for `mount`/`init`, `render`, events, and timers.
pub const SHELL_RENDER_BUDGET_MS: u64 = 16;
/// Cleanup budget (`250ms`) for optional `View::close(cx)` during shutdown.
pub const SHELL_CLOSE_BUDGET_MS: u64 = 250;
const SHELL_STACK_LIMIT_BYTES: usize = 512 * 1024;
/// Sustained CPU cap: each entry has its own 16ms budget, but render + timers + async + events
/// together may average at most half of wall time, with this much burst (leaky bucket).
pub const SHELL_CPU_BURST_MS: u64 = 250;

/// Persistent QuickJS VM hosting one mounted mod `View` instance.
pub struct ModVmInstance {
    // Declare `Persistent` handle before `ctx` and `rt` so Rust drops it first.
    pub(crate) view: Option<Persistent<Object<'static>>>,
    pub(crate) ctx: Option<Context>,
    pub(crate) rt: Runtime,
    pub(crate) bridge: Rc<RefCell<HostBridgeState>>,
    pub(crate) last_tree: Arc<UiNodeSpec>,
    /// Hash of the JSON `last_tree` came from: a render that says the same again costs no parsing.
    last_json: Option<blake3::Hash>,
    mod_dir: PathBuf,
    /// The mod's own pictures by the name it calls them; a reload makes a new VM, and so reads them again.
    art: HashMap<String, UiNodeKind>,
    /// Revision of the host snapshot this mod has been given.
    seen_revision: Option<u64>,
    pub(crate) tripped: bool,
    pub(crate) shut_down: bool,
    pub(crate) last_error: Option<String>,
    /// JS time not yet "paid back" at 50% of wall clock; trips past [`SHELL_CPU_BURST_MS`].
    pub(crate) cpu_debt: Duration,
    pub(crate) cpu_at: Instant,
}

impl Drop for ModVmInstance {
    fn drop(&mut self) {
        self.bridge.borrow_mut().cancel_all_background_work();
        self.view.take();
        self.ctx.take();
    }
}

impl ModVmInstance {
    /// Mounts a mod directory with default host services (`localStorage` in-memory, no async I/O).
    ///
    /// # Errors
    /// Returns [`crate::Error::Runtime`] when QuickJS cannot allocate a runtime at all.
    pub fn mount(mod_dir: &Path, manifest: ModManifest, props: serde_json::Value, checking: bool, host_snap: &OrbisHostSnapshot) -> Result<Self> {
        Self::mount_with_services(mod_dir, manifest, props, checking, host_snap, ModVmServices::default())
    }

    /// Mounts a mod directory with explicit [`ModVmServices`] (`OrbisHome`, `AsyncIoBackend`, grants).
    pub fn mount_with_services(
        mod_dir: &Path,
        manifest: ModManifest,
        props: serde_json::Value,
        checking: bool,
        host_snap: &OrbisHostSnapshot,
        services: ModVmServices,
    ) -> Result<Self> {
        let bridge = Rc::new(RefCell::new(HostBridgeState::new(manifest, props, checking, host_snap.clone(), services)));
        let Ok(rt) = Runtime::new() else {
            let rt = Runtime::new()?;
            let mut vm = Self::empty(rt, None, bridge);
            vm.trip("QuickJS runtime init failed");
            return Ok(vm);
        };
        rt.set_memory_limit(SHELL_HEAP_LIMIT_BYTES);
        rt.set_max_stack_size(SHELL_STACK_LIMIT_BYTES);

        let (resolver, loader) = match (ModModuleResolver::new(mod_dir), ModModuleLoader::new(mod_dir)) {
            (Ok(r), Ok(l)) => (r, l),
            (Err(e), _) | (_, Err(e)) => {
                let mut vm = Self::empty(rt, None, bridge);
                vm.trip(&format!("Mod load error: {e}"));
                return Ok(vm);
            }
        };
        rt.set_loader(resolver, loader);

        let Ok(ctx) = Context::full(&rt) else {
            let mut vm = Self::empty(rt, None, bridge);
            vm.trip("Failed to initialize QuickJS context");
            return Ok(vm);
        };

        let mut vm = Self::empty(rt, Some(ctx), bridge);
        vm.mod_dir = mod_dir.to_path_buf();
        vm.initialize_module();
        Ok(vm)
    }

    fn empty(rt: Runtime, ctx: Option<Context>, bridge: Rc<RefCell<HostBridgeState>>) -> Self {
        Self {
            view: None,
            ctx,
            rt,
            bridge,
            last_tree: Arc::default(),
            last_json: None,
            mod_dir: PathBuf::new(),
            art: HashMap::new(),
            seen_revision: None,
            tripped: false,
            shut_down: false,
            last_error: None,
            cpu_debt: Duration::ZERO,
            cpu_at: Instant::now(),
        }
    }

    fn initialize_module(&mut self) {
        let Some(ctx) = self.ctx.clone() else {
            return;
        };
        let t0 = thread_cpu();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            js_err(c, register_host_bindings(c, &self.bridge), flag, b)?;
            let prom = js_err(c, Module::import(c, "./main.js"), flag, b)?;
            let ns: Object<'_> = js_err(c, prom.finish(), flag, b)?;
            let view = js_err(c, instantiate_view(c, &ns), flag, b)?;
            js_err(c, call_view_init(c, &view, &self.bridge), flag, b)?;
            Ok(Persistent::save(c, view))
        });
        let res = self.charge_cpu(t0, res);
        match res {
            Ok(view) => self.view = Some(view),
            Err(err) => self.trip(&err),
        }
    }

    /// Re-renders JS `View::render(cx)` only if `cx.notify()` marked it dirty or `host_snap` changed
    /// something the last render read.
    pub fn render_if_dirty(&mut self, host_snap: &OrbisHostSnapshot) -> &UiNodeSpec {
        if self.tripped || self.shut_down {
            return &self.last_tree;
        }
        if self.seen_revision != Some(host_snap.revision) {
            self.seen_revision = Some(host_snap.revision);
            let mut bridge = self.bridge.borrow_mut();
            let shown = bridge.set_snapshot(host_snap);
            bridge.dirty |= shown;
        }
        if !self.bridge.borrow().dirty {
            return &self.last_tree;
        }
        let (Some(ctx), Some(view_p)) = (self.ctx.clone(), self.view.clone()) else {
            return &self.last_tree;
        };
        {
            let mut bridge = self.bridge.borrow_mut();
            bridge.in_render = true;
            bridge.parts.begin_render();
        }
        let t0 = thread_cpu();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            let begin: Function<'_> = js_err(c, c.globals().get("__orbis_begin_render"), flag, b)?;
            js_err(c, begin.call::<_, ()>(()), flag, b)?;
            let view = js_err(c, view_p.restore(c), flag, b)?;
            let render_fn: Function<'_> = js_err(c, view.get("render"), flag, b)?;
            let cx_val: Value<'_> = js_err(c, c.globals().get("__orbis_cx"), flag, b)?;
            let el: Value<'_> = js_err(c, render_fn.call((This(view), cx_val)), flag, b)?;
            let ser: Function<'_> = js_err(c, c.globals().get("__orbis_serialize_node"), flag, b)?;
            js_err(c, ser.call::<_, String>((el,)), flag, b)
        });
        self.bridge.borrow_mut().in_render = false;
        let res = self.charge_cpu(t0, res);

        match res.and_then(|json| self.take_tree(&json)) {
            Ok(()) => self.bridge.borrow_mut().dirty = false,
            Err(err) => self.trip(&err),
        }
        &self.last_tree
    }

    /// Makes the tree a render returned as `json` the current one.
    fn take_tree(&mut self, json: &str) -> std::result::Result<(), String> {
        let hash = blake3::hash(json.as_bytes());
        if self.last_json == Some(hash) {
            return Ok(());
        }
        let tree: UiNodeSpec = serde_json::from_str(json).map_err(|e| e.to_string())?;
        // The UI draws the tree outside the JS time budget.
        let n = tree.node_count();
        if n > MAX_UI_NODES {
            return Err(format!("render returned {n} nodes (max {MAX_UI_NODES})"));
        }
        self.last_tree = self.find_art(tree)?.into();
        self.last_json = Some(hash);
        Ok(())
    }
}
