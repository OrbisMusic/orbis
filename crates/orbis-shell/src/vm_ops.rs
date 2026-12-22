use crate::host_bridge::ModActionRequest;
use crate::thread_cpu::thread_cpu;
use crate::vm_exec::{collect_due_timers, drain_completions, js_err, run_with_budget};
use crate::vm_instance::{ModVmInstance, SHELL_CLOSE_BUDGET_MS, SHELL_RENDER_BUDGET_MS};
use rquickjs::function::This;
use rquickjs::{Function, Value};
use std::time::Instant;

impl ModVmInstance {
    /// Invokes rendered event callback `handler_id` with `payload` and returns queued actions.
    pub fn dispatch_event(&mut self, handler_id: u32, payload: serde_json::Value) -> Vec<ModActionRequest> {
        if self.tripped || self.shut_down {
            return Vec::new();
        }
        let Some(ctx) = self.ctx.clone() else {
            return Vec::new();
        };
        let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
        let t0 = thread_cpu();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            let invoke: Function<'_> = js_err(c, c.globals().get("__orbis_invoke_handler"), flag, b)?;
            js_err(c, invoke.call::<_, bool>((handler_id, payload_json)), flag, b)?;
            Ok(())
        });
        let res = self.charge_cpu(t0, res);
        if let Err(err) = res {
            self.trip(&err);
            self.bridge.borrow_mut().mark_dirty();
        }
        self.take_actions()
    }

    /// Fires any scheduled `cx.timer` callbacks due at `now` and returns queued actions.
    pub fn tick_timers(&mut self, now: Instant) -> Vec<ModActionRequest> {
        if self.tripped || self.shut_down {
            return Vec::new();
        }
        let due = collect_due_timers(&mut self.bridge.borrow_mut(), now);
        if due.is_empty() {
            return Vec::new();
        }
        let Some(ctx) = self.ctx.clone() else {
            return Vec::new();
        };
        let t0 = thread_cpu();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            let invoke: Function<'_> = js_err(c, c.globals().get("__orbis_invoke_timer"), flag, b)?;
            for (id, oneshot) in due {
                js_err(c, invoke.call::<_, ()>((id, oneshot)), flag, b)?;
            }
            Ok(())
        });
        let res = self.charge_cpu(t0, res);
        if let Err(err) = res {
            self.trip(&err);
            self.bridge.borrow_mut().mark_dirty();
        }
        self.take_actions()
    }

    /// Settles completed Tokio async I/O promises, drives microtasks, and returns queued actions.
    pub fn poll_async(&mut self) -> Vec<ModActionRequest> {
        if self.tripped || self.shut_down {
            return Vec::new();
        }
        let completed = drain_completions(&mut self.bridge.borrow_mut());
        if completed.is_empty() && !self.rt.is_job_pending() {
            return Vec::new();
        }
        let Some(ctx) = self.ctx.clone() else {
            return Vec::new();
        };
        let t0 = thread_cpu();
        let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
            let b = SHELL_RENDER_BUDGET_MS;
            if !completed.is_empty() {
                let settle: Function<'_> = js_err(c, c.globals().get("__orbis_settle_async"), flag, b)?;
                for item in completed {
                    let (ok, payload) = match item.result {
                        Ok(json) => (true, json),
                        Err(err) => (false, err),
                    };
                    js_err(c, settle.call::<_, ()>((item.id, ok, payload)), flag, b)?;
                }
            }
            Ok(())
        });
        let res = self.charge_cpu(t0, res);
        if let Err(err) = res {
            self.trip(&err);
            self.bridge.borrow_mut().mark_dirty();
        }
        self.take_actions()
    }

    /// Invokes optional `View::close(cx)` under a `250ms` deadline and cancels timers/async work.
    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.bridge.borrow_mut().cancel_all_background_work();
        if !self.tripped
            && let (Some(ctx), Some(view_p)) = (self.ctx.clone(), self.view.take())
        {
            let res = run_with_budget(&self.rt, &ctx, SHELL_CLOSE_BUDGET_MS, |c, flag| {
                let b = SHELL_CLOSE_BUDGET_MS;
                let view = js_err(c, view_p.restore(c), flag, b)?;
                let close_val: Value<'_> = js_err(c, view.get("close"), flag, b)?;
                if let Some(close_fn) = close_val.into_function() {
                    let cx_val: Value<'_> = js_err(c, c.globals().get("__orbis_cx"), flag, b)?;
                    js_err(c, close_fn.call::<_, ()>((This(view), cx_val)), flag, b)?;
                }
                Ok(())
            });
            if let Err(err) = res {
                self.last_error = Some(err);
            }
        } else {
            self.view.take();
        }
        self.ctx.take();
        // Cancel anything View::close may have spawned before it dropped.
        self.bridge.borrow_mut().cancel_all_background_work();
    }

    /// Updates an active `InputState` value inside the VM.
    pub fn set_input_value(&mut self, state_id: &str, value: &str) {
        if !self.tripped
            && !self.shut_down
            && let Some(ctx) = self.ctx.clone()
        {
            // Budgeted like every other entry: the mod can override `__orbis_set_input`, and an
            // unbudgeted infinite loop here would hang the UI thread on each keystroke.
            let t0 = thread_cpu();
            let res = run_with_budget(&self.rt, &ctx, SHELL_RENDER_BUDGET_MS, |c, flag| {
                let b = SHELL_RENDER_BUDGET_MS;
                let f: Function<'_> = js_err(c, c.globals().get("__orbis_set_input"), flag, b)?;
                js_err(c, f.call::<_, ()>((state_id, value)), flag, b)
            });
            let res = self.charge_cpu(t0, res);
            if let Err(err) = res {
                self.trip(&err);
                self.bridge.borrow_mut().mark_dirty();
            }
        }
    }
}
