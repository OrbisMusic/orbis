//! Persistent per-mod QuickJS VM instance with heap cap, interrupt budgets, and retained `View`.

use crate::host_bridge::{HostBridgeState, ModActionRequest, ModVmServices, OrbisHostSnapshot};
use crate::module_loader::{ModModuleLoader, ModModuleResolver};
use crate::spec::UiNodeSpec;
use crate::vm_bindings::register_host_bindings;
use crate::vm_exec::{call_view_init, instantiate_view, js_err, run_with_budget};
use orbis_deck::{ModManifest, UserSettings};
use rquickjs::function::This;
use rquickjs::{Context, Function, Module, Object, Persistent, Runtime, Value};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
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
    pub(crate) last_tree: UiNodeSpec,
    pub(crate) last_rendered_revision: Option<u64>,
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
    #[must_use]
    pub fn mount(
        mod_dir: &Path,
        manifest: ModManifest,
        props: serde_json::Value,
        checking: bool,
        host_snap: &OrbisHostSnapshot,
    ) -> Self {
        Self::mount_with_services(
            mod_dir,
            manifest,
            props,
            checking,
            host_snap,
            ModVmServices::default(),
        )
    }

    /// Mounts a mod directory with explicit [`ModVmServices`] (`OrbisHome`, `AsyncIoBackend`, grants).
    #[must_use]
    pub fn mount_with_services(
        mod_dir: &Path,
        manifest: ModManifest,
        props: serde_json::Value,
        checking: bool,
        host_snap: &OrbisHostSnapshot,
        services: ModVmServices,
    ) -> Self {
        let bridge = Rc::new(RefCell::new(HostBridgeState::new(
            manifest,
            props,
            checking,
            host_snap.clone(),
            services,
        )));
        let Ok(rt) = Runtime::new() else {
            let rt = Runtime::new().expect("fallback QuickJS runtime");
            let mut vm = Self::empty(rt, None, bridge);
            vm.trip("QuickJS runtime init failed");
            return vm;
        };
        rt.set_memory_limit(SHELL_HEAP_LIMIT_BYTES);
        rt.set_max_stack_size(SHELL_STACK_LIMIT_BYTES);

        let (resolver, loader) = match (
            ModModuleResolver::new(mod_dir),
            ModModuleLoader::new(mod_dir),
        ) {
            (Ok(r), Ok(l)) => (r, l),
            (Err(e), _) | (_, Err(e)) => {
                let mut vm = Self::empty(rt, None, bridge);
                vm.trip(&format!("Mod load error: {e}"));
                return vm;
            }
        };
        rt.set_loader(resolver, loader);

        let Ok(ctx) = Context::full(&rt) else {
            let mut vm = Self::empty(rt, None, bridge);
            vm.trip("Failed to initialize QuickJS context");
            return vm;
        };

        let mut vm = Self::empty(rt, Some(ctx), bridge);
        vm.initialize_module();
        vm
    }

    fn empty(rt: Runtime, ctx: Option<Context>, bridge: Rc<RefCell<HostBridgeState>>) -> Self {
        Self {
            view: None,
            ctx,
            rt,
            bridge,
            last_tree: UiNodeSpec::default(),
            last_rendered_revision: None,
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
        let t0 = Instant::now();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            js_err(c, register_host_bindings(c, &self.bridge), flag, b)?;
            let prom = js_err(c, Module::import(c, "./main.js"), flag, b)?;
            let ns: Object = js_err(c, prom.finish(), flag, b)?;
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

    /// Re-renders JS `View::render(cx)` only if `cx.notify()` marked dirty or `host_snap.revision` changed.
    pub fn render_if_dirty(&mut self, host_snap: &OrbisHostSnapshot) -> &UiNodeSpec {
        if self.tripped || self.shut_down {
            return &self.last_tree;
        }
        let rev_changed = self.last_rendered_revision != Some(host_snap.revision);
        if !self.bridge.borrow().dirty && !rev_changed {
            return &self.last_tree;
        }
        if rev_changed {
            self.bridge.borrow_mut().set_snapshot(host_snap);
        }
        let (Some(ctx), Some(view_p)) = (self.ctx.clone(), self.view.clone()) else {
            return &self.last_tree;
        };
        self.bridge.borrow_mut().in_render = true;
        let t0 = Instant::now();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            let begin: Function = js_err(c, c.globals().get("__orbis_begin_render"), flag, b)?;
            js_err(c, begin.call::<_, ()>(()), flag, b)?;
            let view = js_err(c, view_p.restore(c), flag, b)?;
            let render_fn: Function = js_err(c, view.get("render"), flag, b)?;
            let cx_val: Value = js_err(c, c.globals().get("__orbis_cx"), flag, b)?;
            let el: Value = js_err(c, render_fn.call((This(view), cx_val)), flag, b)?;
            let ser: Function = js_err(c, c.globals().get("__orbis_serialize_node"), flag, b)?;
            js_err(c, ser.call::<_, String>((el,)), flag, b)
        });
        self.bridge.borrow_mut().in_render = false;
        let res = self.charge_cpu(t0, res);

        let parsed = res.and_then(|j| serde_json::from_str::<UiNodeSpec>(&j).map_err(|e| e.to_string()));
        // The tree is rebuilt natively every frame, outside the JS time budget.
        let parsed = parsed.and_then(|t| match t.node_count() {
            n if n > MAX_UI_NODES => Err(format!("render returned {n} nodes (max {MAX_UI_NODES})")),
            _ => Ok(t),
        });
        match parsed {
            Ok(tree) => {
                self.last_tree = tree;
                self.last_rendered_revision = Some(host_snap.revision);
                self.bridge.borrow_mut().dirty = false;
            }
            Err(err) => self.trip(&err),
        }
        &self.last_tree
    }

    /// Updates effective [`UserSettings`] used for capability enforcement on subsequent async I/O.
    pub fn set_settings(&mut self, settings: UserSettings) {
        self.bridge.borrow_mut().services.settings = settings;
    }

    /// Drains and returns all queued [`ModActionRequest`] items, and saves `localStorage` changes
    /// (call once per host tick; per-step entry points only queue).
    pub fn drain_actions(&mut self) -> Vec<ModActionRequest> {
        self.bridge.borrow_mut().storage.flush_if_dirty();
        self.take_actions()
    }

    pub(crate) fn take_actions(&mut self) -> Vec<ModActionRequest> {
        std::mem::take(&mut self.bridge.borrow_mut().pending_actions)
    }

    #[must_use]
    pub fn is_tripped(&self) -> bool {
        self.tripped
    }

    #[must_use]
    pub fn error_message(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    #[must_use]
    pub fn current_tree(&self) -> &UiNodeSpec {
        &self.last_tree
    }

    #[must_use]
    pub fn check_warnings(&self) -> Vec<String> {
        self.bridge.borrow().check_warnings.clone()
    }

    #[must_use]
    pub fn async_errors(&self) -> Vec<String> {
        self.bridge.borrow().async_errors.clone()
    }

    #[must_use]
    pub fn pending_async_count(&self) -> usize {
        self.bridge.borrow().pending_async.len()
    }

    #[must_use]
    pub fn active_timer_count(&self) -> usize {
        self.bridge.borrow().timers.len()
    }

    /// Bills JS time spent since `started` and turns `res` into an error once the mod's sustained
    /// CPU share exceeds the leaky-bucket cap.
    pub(crate) fn charge_cpu<T>(&mut self, started: Instant, res: Result<T, String>) -> Result<T, String> {
        let now = Instant::now();
        let wall = now.saturating_duration_since(self.cpu_at);
        self.cpu_debt = (self.cpu_debt + now.saturating_duration_since(started)).saturating_sub(wall / 2);
        self.cpu_at = now;
        if self.cpu_debt > Duration::from_millis(SHELL_CPU_BURST_MS) {
            return Err("mod exceeded its CPU budget (more than 50% of wall time sustained)".into());
        }
        res
    }

    pub(crate) fn trip(&mut self, msg: &str) {
        // Error text can come straight from a mod exception; it is stored, rendered and written to `.error`.
        let msg: String = msg.chars().take(4096).collect();
        let msg = msg.as_str();
        self.tripped = true;
        self.last_error = Some(msg.to_string());
        self.bridge.borrow_mut().cancel_all_background_work();
        let name = self.bridge.borrow().manifest.name.clone();
        self.last_tree = UiNodeSpec::error_card(format!("Mod Error ({name})"), msg);
        self.rt.run_gc();
    }
}
