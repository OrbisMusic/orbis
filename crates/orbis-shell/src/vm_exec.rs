use crate::host_bridge::{AsyncCompletion, HostBridgeState};
use rquickjs::function::This;
use rquickjs::{
    CatchResultExt, CaughtError, Constructor, Context, Ctx, Error, Exception, Function, Object,
    Runtime, Value,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct InterruptGuard {
    rt: Runtime,
}

impl Drop for InterruptGuard {
    fn drop(&mut self) {
        self.rt.set_interrupt_handler(None);
    }
}

pub(crate) fn run_with_budget<T, F>(
    rt: &Runtime,
    ctx: &Context,
    budget_ms: u64,
    f: F,
) -> Result<T, String>
where
    F: FnOnce(&Ctx<'_>, &AtomicBool) -> Result<T, String>,
{
    let started = Instant::now();
    let budget = Duration::from_millis(budget_ms);
    let timed_out = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&timed_out);
    rt.set_interrupt_handler(Some(Box::new(move || {
        if started.elapsed() >= budget {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    })));
    let _guard = InterruptGuard { rt: rt.clone() };
    let val = ctx.with(|c| f(&c, &timed_out))?;
    drain_jobs(rt, started, budget, &timed_out, budget_ms)?;
    Ok(val)
}

pub(crate) fn instantiate_view<'js>(
    ctx: &Ctx<'js>,
    ns: &Object<'js>,
) -> rquickjs::Result<Object<'js>> {
    let default_val: Value = ns.get("default")?;
    let instance = if let Ok(ctor) = Constructor::from_value(default_val.clone()) {
        ctor.construct::<_, Object>(())?
    } else if let Some(obj) = default_val.into_object() {
        obj
    } else {
        return Err(Exception::throw_type(
            ctx,
            "mod must default-export a View class",
        ));
    };
    if !instance.get::<_, Value>("render")?.is_function() {
        return Err(Exception::throw_type(
            ctx,
            "mod View must define render(cx)",
        ));
    }
    Ok(instance)
}

pub(crate) fn call_view_init<'js>(
    ctx: &Ctx<'js>,
    view: &Object<'js>,
    bridge: &Rc<RefCell<HostBridgeState>>,
) -> rquickjs::Result<()> {
    let init_val: Value = view.get("init")?;
    let Some(init_fn) = init_val.into_function() else {
        return Ok(());
    };
    let props_json = bridge.borrow().props_json.clone();
    let json_ns: Object = ctx.globals().get("JSON")?;
    let parse_fn: Function = json_ns.get("parse")?;
    let props_val: Value = parse_fn.call((props_json,))?;
    let cx_val: Value = ctx.globals().get("__orbis_cx")?;
    init_fn.call::<_, ()>((This(view.clone()), props_val, cx_val))
}

pub(crate) fn drain_jobs(
    rt: &Runtime,
    started: Instant,
    budget: Duration,
    timed_out: &AtomicBool,
    budget_ms: u64,
) -> Result<(), String> {
    while rt.is_job_pending() {
        if timed_out.load(Ordering::Relaxed) || started.elapsed() >= budget {
            timed_out.store(true, Ordering::Relaxed);
            return Err(format!("mod exceeded {budget_ms}ms execution budget"));
        }
        match rt.execute_pending_job() {
            Ok(true) => {}
            Ok(false) => break,
            Err(job_err) => {
                let msg = job_err.0.with(|ctx| {
                    let caught = CaughtError::from_error(&ctx, Error::Exception);
                    format_caught(timed_out, budget_ms, caught)
                });
                return Err(msg);
            }
        }
    }
    Ok(())
}

pub(crate) fn collect_due_timers(st: &mut HostBridgeState, now: Instant) -> Vec<(u64, bool)> {
    let due_ids: Vec<u64> = st
        .timers
        .iter()
        .filter_map(|(&id, t)| (t.next_fire <= now).then_some(id))
        .collect();
    let mut out = Vec::with_capacity(due_ids.len());
    for id in due_ids {
        if let Some(t) = st.timers.get_mut(&id) {
            if let Some(interval) = t.interval {
                t.next_fire = now + interval;
                out.push((id, false));
            } else {
                st.timers.remove(&id);
                out.push((id, true));
            }
        }
    }
    out
}

pub(crate) fn drain_completions(st: &mut HostBridgeState) -> Vec<AsyncCompletion> {
    let mut out = Vec::new();
    while let Ok(item) = st.completion_rx.try_recv() {
        st.pending_async.remove(&item.id);
        out.push(item);
    }
    out
}

pub(crate) fn format_caught(
    timed_out: &AtomicBool,
    budget_ms: u64,
    err: CaughtError<'_>,
) -> String {
    if timed_out.load(Ordering::Relaxed) {
        return format!("mod exceeded {budget_ms}ms execution budget");
    }
    if matches!(&err, CaughtError::Error(Error::Allocation)) {
        return "mod exceeded 32 MiB memory limit".into();
    }
    let text = err.to_string();
    if text.to_ascii_lowercase().contains("out of memory") {
        return "mod exceeded 32 MiB memory limit".into();
    }
    text
}

pub(crate) fn js_err<T>(
    ctx: &Ctx<'_>,
    res: rquickjs::Result<T>,
    timed_out: &AtomicBool,
    budget_ms: u64,
) -> Result<T, String> {
    res.catch(ctx)
        .map_err(|e| format_caught(timed_out, budget_ms, e))
}
