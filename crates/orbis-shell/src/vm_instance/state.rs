//! Accessors, settings, CPU billing and trip handling for [`ModVmInstance`].

use super::{ModVmInstance, SHELL_CPU_BURST_MS};
use crate::host_bridge::ModActionRequest;
use crate::spec::UiNodeSpec;
use crate::thread_cpu::thread_cpu;
use orbis_deck::UserSettings;
use std::time::{Duration, Instant};

impl ModVmInstance {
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

    /// Earliest `cx.timer` deadline; `None` when no timer will fire.
    #[must_use]
    pub fn next_timer_deadline(&self) -> Option<Instant> {
        if self.tripped || self.shut_down {
            return None;
        }
        self.bridge.borrow().timers.values().map(|t| t.next_fire).min()
    }

    /// Bytes currently allocated by this VM's QuickJS heap.
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        usize::try_from(self.rt.memory_usage().memory_used_size).unwrap_or(0)
    }

    /// Bills the CPU time this thread spent since `started` and turns `res` into an error once the mod's sustained
    /// CPU share exceeds the leaky-bucket cap.
    pub(crate) fn charge_cpu<T>(&mut self, started: Duration, res: Result<T, String>) -> Result<T, String> {
        let now = Instant::now();
        let wall = now.saturating_duration_since(self.cpu_at);
        self.cpu_debt = (self.cpu_debt + thread_cpu().saturating_sub(started)).saturating_sub(wall / 2);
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
        self.last_tree = UiNodeSpec::error_card(format!("Mod Error ({name})"), msg).into();
        self.view = None;
        self.ctx = None;
        self.rt.run_gc();
    }
}
