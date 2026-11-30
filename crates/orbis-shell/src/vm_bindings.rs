use crate::host_bridge::{HostBridgeState, ModTimer};
use crate::vm_async::{push_host_action, start_host_async};
use rquickjs::{Ctx, Function, Object, Result as JsResult};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Most live timers one mod may hold.
const MAX_TIMERS: usize = 256;

pub(crate) fn register_host_bindings<'js>(
    ctx: &Ctx<'js>,
    bridge: &Rc<RefCell<HostBridgeState>>,
) -> JsResult<()> {
    let host = Object::new(ctx.clone())?;
    bind_readers_and_actions(ctx, &host, bridge)?;
    bind_storage_and_timers(ctx, &host, bridge)?;
    bind_async_and_diag(ctx, &host, bridge)?;
    ctx.globals().set("__orbis_native", host)?;
    Ok(())
}

fn bind_readers_and_actions<'js>(
    ctx: &Ctx<'js>,
    host: &Object<'js>,
    bridge: &Rc<RefCell<HostBridgeState>>,
) -> JsResult<()> {
    let b = Rc::clone(bridge);
    host.set(
        "snapshotRevision",
        Function::new(ctx.clone(), move || b.borrow().snapshot.revision)?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "snapshotJson",
        Function::new(ctx.clone(), move || b.borrow().snapshot_json.clone())?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "propsJson",
        Function::new(ctx.clone(), move || b.borrow().props_json.clone())?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "isChecking",
        Function::new(ctx.clone(), move || b.borrow().checking)?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "notifyDirty",
        Function::new(ctx.clone(), move || b.borrow_mut().mark_dirty())?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "sharedGet",
        Function::new(ctx.clone(), move |key: String| -> Option<String> {
            let st = b.borrow();
            let val = st
                .shared_overrides
                .get(&key)
                .or_else(|| st.snapshot.shared.get(&key))?;
            serde_json::to_string(val).ok()
        })?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "pushAction",
        Function::new(ctx.clone(), move |kind: String, payload_json: String| {
            push_host_action(&mut b.borrow_mut(), &kind, &payload_json);
        })?,
    )?;
    Ok(())
}

fn bind_storage_and_timers<'js>(
    ctx: &Ctx<'js>,
    host: &Object<'js>,
    bridge: &Rc<RefCell<HostBridgeState>>,
) -> JsResult<()> {
    let b = Rc::clone(bridge);
    host.set(
        "storageGet",
        Function::new(ctx.clone(), move |k: String| b.borrow().storage.get(&k))?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "storageSet",
        Function::new(ctx.clone(), move |k: String, v: String| {
            b.borrow_mut().storage.set(k, v);
        })?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "storageRemove",
        Function::new(ctx.clone(), move |k: String| {
            b.borrow_mut().storage.remove(&k);
        })?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "storageClear",
        Function::new(ctx.clone(), move || b.borrow_mut().storage.clear())?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "timerSchedule",
        Function::new(ctx.clone(), move |ms: u64, repeat: bool| -> u64 {
            let mut st = b.borrow_mut();
            // Timers live outside the QuickJS memory cap and are scanned every tick; 0 = not scheduled.
            if st.timers.len() >= MAX_TIMERS { return 0; }
            let id = st.next_timer_id;
            st.next_timer_id += 1;
            let delay = Duration::from_millis(if repeat { ms.max(1) } else { ms });
            st.timers.insert(
                id,
                ModTimer {
                    id,
                    interval: repeat.then_some(delay),
                    next_fire: Instant::now() + delay,
                },
            );
            id
        })?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "timerCancel",
        Function::new(ctx.clone(), move |id: u64| {
            b.borrow_mut().timers.remove(&id);
        })?,
    )?;
    Ok(())
}

fn bind_async_and_diag<'js>(
    ctx: &Ctx<'js>,
    host: &Object<'js>,
    bridge: &Rc<RefCell<HostBridgeState>>,
) -> JsResult<()> {
    let b = Rc::clone(bridge);
    host.set(
        "startAsync",
        Function::new(
            ctx.clone(),
            move |id: u64, op: String, payload_json: String| -> Option<String> {
                start_host_async(&mut b.borrow_mut(), id, &op, &payload_json).err()
            },
        )?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "reportWarning",
        Function::new(ctx.clone(), move |msg: String| {
            push_capped(&mut b.borrow_mut().check_warnings, msg);
        })?,
    )?;
    let b = Rc::clone(bridge);
    host.set(
        "reportError",
        Function::new(ctx.clone(), move |msg: String| {
            push_capped(&mut b.borrow_mut().async_errors, msg);
        })?,
    )?;
    Ok(())
}

/// These logs live outside the QuickJS heap limit, so a mod logging in a loop must not grow them forever.
pub(crate) fn push_capped(log: &mut Vec<String>, msg: String) {
    const MAX_ENTRIES: usize = 64;
    const MAX_CHARS: usize = 4096;
    if log.len() < MAX_ENTRIES {
        log.push(msg.chars().take(MAX_CHARS).collect());
    }
}
