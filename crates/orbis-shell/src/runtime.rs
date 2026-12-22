//! Multi-mod `ShellRuntime` registry with state retention, last-good hot-reload, and error isolation.

use crate::anim::tree_has_live_motion;
use crate::capabilities::CapabilityEnforcer;
use crate::host_bridge::{LibraryReader, ModActionRequest, OrbisHostSnapshot};
use crate::io_backend::AsyncIoBackend;
use crate::runtime_ops::{
    MountEnv, MountedMod, apply_shared_actions, persist_shared_actions, record_runtime_trip, reload_mod_impl, shutdown_entry, step_all_vms, sync_mounts_impl,
};
use crate::shell_budget::enforce_total_heap;
use crate::spec::UiNodeSpec;
use crate::vm_instance::ModVmInstance;
use orbis_control::TokioRuntimeHost;
use orbis_deck::{OrbisHome, SharedStore, UserSettings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// Declarative mount slot binding a layout/overlay `mount_key` to a mod directory and `props`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModMountSpec {
    pub mount_key: String,
    pub mod_name: String,
    #[serde(default)]
    pub props: Value,
}

/// Persistent multi-mod runtime managing mounted QuickJS `ModVmInstance` slots.
pub struct ShellRuntime {
    home: OrbisHome,
    io: Option<AsyncIoBackend>,
    settings: UserSettings,
    shared_store: Option<Rc<RefCell<SharedStore>>>,
    library: Option<LibraryReader>,
    mounts: BTreeMap<String, MountedMod>,
    queued_actions: Vec<ModActionRequest>,
    missing_mount_tree: Arc<UiNodeSpec>,
}

impl Drop for ShellRuntime {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

impl ShellRuntime {
    /// Creates a synchronous `ShellRuntime` without Tokio async I/O (`io = None`).
    #[must_use]
    pub fn new(home: OrbisHome, enforcer: Arc<CapabilityEnforcer>) -> Self {
        Self::with_tokio(home, enforcer, None, UserSettings::default())
    }

    /// Creates a `ShellRuntime` wired with an optional `TokioRuntimeHost` and effective [`UserSettings`].
    #[must_use]
    pub fn with_tokio(home: OrbisHome, enforcer: Arc<CapabilityEnforcer>, tokio: Option<Arc<TokioRuntimeHost>>, settings: UserSettings) -> Self {
        let io = tokio.map(|rt| AsyncIoBackend::new(rt.as_ref(), enforcer));
        Self {
            home,
            io,
            settings,
            shared_store: None,
            library: None,
            mounts: BTreeMap::new(),
            queued_actions: Vec::new(),
            missing_mount_tree: UiNodeSpec::error_card("Mod Not Mounted", "mount key is not registered in ShellRuntime").into(),
        }
    }

    /// Updates effective [`UserSettings`] on the runtime and every live mounted VM.
    pub fn set_settings(&mut self, settings: UserSettings) {
        self.settings = settings.clone();
        for entry in self.mounts.values_mut() {
            if let Some(ref mut vm) = entry.vm {
                vm.set_settings(settings.clone());
            }
        }
    }

    /// Alias for [`Self::set_settings`].
    pub fn update_settings(&mut self, settings: UserSettings) {
        self.set_settings(settings);
    }

    /// Attaches a [`SharedStore`] (`shared.json`) used to persist `orbis.setShared` actions.
    pub fn set_shared_store(&mut self, store: SharedStore) {
        self.shared_store = Some(Rc::new(RefCell::new(store)));
    }

    /// Lets mods read the app's library with `orbis.library`.
    pub fn set_library(&mut self, library: LibraryReader) {
        for vm in self.mounts.values_mut().filter_map(|e| e.vm.as_mut()) {
            vm.bridge.borrow_mut().services.library = Some(library.clone());
        }
        self.library = Some(library);
    }

    /// Reconciles active mounts with `mounts`: shuts down removed keys, keeps unchanged mounts
    /// alive, mounts new or modified keys, and isolates failures into `ErrorCard` + `.error` files.
    pub fn sync_mounts(&mut self, mounts: &[ModMountSpec], snap: &OrbisHostSnapshot) {
        let env = MountEnv {
            home: &self.home,
            io: self.io.as_ref(),
            settings: &self.settings,
            shared_store: self.shared_store.as_ref(),
            library: self.library.as_ref(),
        };
        sync_mounts_impl(env, &mut self.mounts, &mut self.queued_actions, mounts, snap);
    }

    /// Hot-reloads all mounted instances of `mod_name`, retaining working VMs and `last_good_tree`
    /// on failure and clearing `mods/<mod_name>.error` only when every instance succeeds.
    ///
    /// # Errors
    /// Returns an error string when manifest loading, JS compilation, `init`, or initial `render`
    /// fails or trips runtime limits; previous live VMs remain active in that case.
    pub fn reload_mod(&mut self, mod_name: &str, snap: &OrbisHostSnapshot) -> crate::error::Result<()> {
        let env = MountEnv {
            home: &self.home,
            io: self.io.as_ref(),
            settings: &self.settings,
            shared_store: self.shared_store.as_ref(),
            library: self.library.as_ref(),
        };
        reload_mod_impl(env, &mut self.mounts, &mut self.queued_actions, mod_name, snap).map_err(crate::error::Error::Mount)
    }

    /// Renders `mount_key` if dirty or when `snap` changed something it shows, returning the active [`UiNodeSpec`].
    pub fn render_block(&mut self, mount_key: &str, snap: &OrbisHostSnapshot) -> &Arc<UiNodeSpec> {
        let Some(entry) = self.mounts.get_mut(mount_key) else {
            return &self.missing_mount_tree;
        };
        if let Some(ref mut vm) = entry.vm {
            let was_tripped = vm.is_tripped();
            let _ = vm.render_if_dirty(snap);
            record_runtime_trip(&self.home, entry, was_tripped);
            if let Some(ref vm) = entry.vm {
                return &vm.last_tree;
            }
        }
        &entry.last_good_tree
    }

    /// Dispatches a rendered UI callback on `mount_key`, returning queued actions.
    pub fn dispatch_event(&mut self, mount_key: &str, handler_id: u32, payload: Value) -> Vec<ModActionRequest> {
        let Some(entry) = self.mounts.get_mut(mount_key) else {
            return Vec::new();
        };
        let Some(ref mut vm) = entry.vm else {
            return Vec::new();
        };
        let was_tripped = vm.is_tripped();
        let actions = vm.dispatch_event(handler_id, payload);
        record_runtime_trip(&self.home, entry, was_tripped);
        persist_shared_actions(self.shared_store.as_ref(), actions)
    }

    /// Fires due `cx.timer` callbacks across all mounted VMs and returns queued actions.
    pub fn tick_timers(&mut self, now: Instant) -> Vec<ModActionRequest> {
        let out = step_all_vms(&self.home, &mut self.mounts, |vm| vm.tick_timers(now));
        persist_shared_actions(self.shared_store.as_ref(), out)
    }

    /// Settles completed Tokio async calls and microtasks across all mounted VMs.
    pub fn poll_async(&mut self) -> Vec<ModActionRequest> {
        let out = step_all_vms(&self.home, &mut self.mounts, ModVmInstance::poll_async);
        persist_shared_actions(self.shared_store.as_ref(), out)
    }

    /// Returns `true` when any mounted mod tree declares animations or 120Hz audio primitives.
    #[must_use]
    pub fn has_live_motion(&self) -> bool {
        self.mounts.values().any(|entry| {
            let tree = entry.vm.as_ref().map_or(&*entry.last_good_tree, ModVmInstance::current_tree);
            tree_has_live_motion(tree)
        })
    }

    /// Earliest `cx.timer` deadline across mounted VMs; `None` when no timer is live.
    #[must_use]
    pub fn next_timer_deadline(&self) -> Option<Instant> {
        self.mounts.values().filter_map(|e| e.vm.as_ref()?.next_timer_deadline()).min()
    }

    /// `true` while any mounted VM waits on an async call (completions have no deadline, so the host polls).
    #[must_use]
    pub fn has_pending_async(&self) -> bool {
        self.mounts.values().any(|e| e.vm.as_ref().is_some_and(|vm| vm.pending_async_count() > 0))
    }

    /// Trips the largest VM while all heaps together exceed the total budget; `true` when one tripped.
    pub fn enforce_heap_budget(&mut self) -> bool {
        enforce_total_heap(&self.home, &mut self.mounts)
    }

    /// Updates an active `InputState` value inside `mount_key`.
    pub fn set_input_value(&mut self, mount_key: &str, state_id: &str, value: &str) {
        if let Some(entry) = self.mounts.get_mut(mount_key)
            && let Some(ref mut vm) = entry.vm
        {
            vm.set_input_value(state_id, value);
        }
    }

    /// Drains all queued [`ModActionRequest`] items across mounted VMs and recent unmounts, then
    /// saves `localStorage` and `shared.json` changes on background writer threads.
    pub fn drain_actions(&mut self) -> Vec<ModActionRequest> {
        let mut out = std::mem::take(&mut self.queued_actions);
        for entry in self.mounts.values_mut() {
            if let Some(ref mut vm) = entry.vm {
                out.extend(vm.drain_actions());
            }
        }
        let out = persist_shared_actions(self.shared_store.as_ref(), out);
        // The host calls this once per tick, so `shared.json` is written at most that often.
        if let Some(store) = self.shared_store.as_ref() {
            store.borrow_mut().flush();
        }
        out
    }

    /// Cleanly shuts down every mounted VM, flushes `SetShared` actions, and clears the registry.
    pub fn shutdown_all(&mut self) {
        for (_, entry) in std::mem::take(&mut self.mounts) {
            shutdown_entry(entry, &mut self.queued_actions);
        }
        apply_shared_actions(self.shared_store.as_ref(), &self.queued_actions);
        if let Some(store) = self.shared_store.as_ref() {
            store.borrow_mut().flush();
        }
    }

    /// Returns the number of registered mount slots.
    #[must_use]
    pub fn mounted_count(&self) -> usize {
        self.mounts.len()
    }

    /// Returns the latest mount or runtime error recorded on `mount_key`, if any.
    #[must_use]
    pub fn mount_error(&self, mount_key: &str) -> Option<&str> {
        self.mounts.get(mount_key).and_then(|e| e.error.as_deref())
    }
}
