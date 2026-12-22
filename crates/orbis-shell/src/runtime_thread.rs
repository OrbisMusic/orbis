//! The `orbis-shell` thread: it owns every QuickJS VM (they are not `Send`), so a slow mod never stalls a UI frame.
//! The UI sends [`ShellRequest`]s and drains [`ShellReply`]s without ever waiting; a mod that is still rendering
//! leaves its previous tree on screen.

use crate::capabilities::CapabilityEnforcer;
use crate::host_bridge::{LibraryReader, ModActionRequest, OrbisHostSnapshot};
use crate::runtime::{ModMountSpec, ShellRuntime};
use crate::shell_budget::CpuWindow;
use crate::spec::UiNodeSpec;
use crate::thread_cpu::thread_cpu;
use orbis_control::TokioRuntimeHost;
use orbis_deck::{OrbisHome, SharedStore, UserSettings};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// shortcut: async I/O completions carry no deadline, so only while a call is in flight the thread polls this often;
/// give `HostBridgeState` a wake channel if that ever matters. Timers sleep until their exact deadline.
const ASYNC_POLL_INTERVAL: Duration = Duration::from_millis(33);
/// The summed-heap check walks every VM's heap, so it runs at most this often.
const HEAP_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// A message from the UI to the shell thread; handled in order, then every mount renders once (latest snapshot wins).
#[derive(Debug)]
pub enum ShellRequest {
    /// Boxed: settings dwarf every other request.
    Settings(Box<UserSettings>),
    Snapshot(Arc<OrbisHostSnapshot>),
    Mounts(Vec<ModMountSpec>),
    /// Hot-reloads `mod_name`; `report` turns a failure into an error toast.
    Reload {
        mod_name: String,
        report: bool,
    },
    Event {
        mount_key: String,
        handler: u32,
        payload: Value,
    },
    /// Like `Event`, for the pointer moving: of several in a row for one handler only the last is delivered.
    Move {
        mount_key: String,
        handler: u32,
        payload: Value,
    },
    /// What answers `orbis.library`.
    Library(LibraryReader),
    InputValue {
        mount_key: String,
        state_id: String,
        value: String,
    },
}

/// A message from the shell thread to the UI.
#[derive(Debug)]
pub enum ShellReply {
    /// The latest tree of `mount_key` (an `ErrorCard` when the mod failed) and its error; sent only when either changed.
    Tree {
        mount_key: String,
        tree: Arc<UiNodeSpec>,
        error: Option<String>,
    },
    /// The mod at this mount key was reloaded: it knows nothing of what it was told before. Comes before its new tree.
    Restarted(String),
    Actions(Vec<ModActionRequest>),
}

/// UI-side handle of the `orbis-shell` thread; dropping it closes the channel, runs the mods' close hooks (each bounded
/// by `SHELL_CLOSE_BUDGET_MS`), flushes `shared.json` and joins the thread.
pub struct ShellThread {
    tx: Option<Sender<ShellRequest>>,
    rx: Receiver<ShellReply>,
    join: Option<JoinHandle<()>>,
}

impl ShellThread {
    /// Starts the thread; `wake` runs on it after replies were queued, so the UI can drain them.
    ///
    /// # Errors
    /// Fails when the OS cannot spawn the thread.
    pub fn spawn(home: OrbisHome, settings: UserSettings, wake: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let (tx, requests) = channel();
        let (replies, rx) = channel();
        let join = std::thread::Builder::new().name("orbis-shell".into()).spawn(move || {
            orbis_control::set_user_initiated_qos();
            let enforcer = Arc::new(CapabilityEnforcer::new(home.clone()));
            let tokio = TokioRuntimeHost::start().ok().map(Arc::new);
            let mut rt = ShellRuntime::with_tokio(home.clone(), enforcer, tokio, settings);
            rt.set_shared_store(SharedStore::load(&home.paths().shared));
            ShellLoop::default().run(&mut rt, &requests, &replies, &wake);
        })?;
        Ok(Self { tx: Some(tx), rx, join: Some(join) })
    }

    /// Queues `req`; never blocks.
    pub fn send(&self, req: ShellRequest) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(req);
        }
    }

    /// Replies that arrived since the last call; never blocks.
    pub fn drain(&self) -> impl Iterator<Item = ShellReply> + '_ {
        self.rx.try_iter()
    }
}

impl Drop for ShellThread {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[derive(Default)]
struct ShellLoop {
    snap: Arc<OrbisHostSnapshot>,
    mounts: Vec<ModMountSpec>,
    /// What the UI holds per mount, so unchanged trees are not sent again.
    sent: HashMap<String, (Arc<UiNodeSpec>, Option<String>)>,
    /// Mods reloaded since trees were last published.
    restarted: Vec<String>,
    cpu: CpuWindow,
    /// Set while rendering waits for the CPU window to free up.
    render_at: Option<Instant>,
    last_heap_check: Option<Instant>,
}

impl ShellLoop {
    fn run(mut self, rt: &mut ShellRuntime, requests: &Receiver<ShellRequest>, replies: &Sender<ShellReply>, wake: &dyn Fn()) {
        loop {
            // An idle shell thread sleeps until the next message, timer deadline or deferred render: 0% CPU.
            let first = match self.wait(rt) {
                None => match requests.recv() {
                    Ok(req) => Some(req),
                    Err(_) => return,
                },
                Some(d) => match requests.recv_timeout(d) {
                    Ok(req) => Some(req),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
            };
            let started = thread_cpu();
            let mut actions = Vec::new();
            // Everything queued meanwhile is handled before the single render pass below: requests coalesce.
            let mut queued: Vec<ShellRequest> = first.into_iter().chain(requests.try_iter()).collect();
            queued.dedup_by(|next, held| {
                let same = matches!((&*next, &*held),
                    (ShellRequest::Move { mount_key: a, handler: x, .. }, ShellRequest::Move { mount_key: b, handler: y, .. }) if a == b && x == y);
                if same {
                    std::mem::swap(next, held);
                }
                same
            });
            for req in queued {
                self.handle(rt, req, &mut actions);
            }
            if self.cpu.retry_at(Instant::now()).is_none() {
                actions.extend(rt.tick_timers(Instant::now()));
                actions.extend(rt.poll_async());
            }
            actions.extend(rt.drain_actions());
            if self.last_heap_check.is_none_or(|t| t.elapsed() >= HEAP_CHECK_INTERVAL) {
                self.last_heap_check = Some(Instant::now());
                rt.enforce_heap_budget();
            }
            self.cpu.record(Instant::now(), thread_cpu().saturating_sub(started));
            let mut woke = false;
            // Over the CPU cap, rendering waits (the UI keeps its previous tree and never blocks).
            self.render_at = self.cpu.retry_at(Instant::now());
            if self.render_at.is_none() {
                let render_started = thread_cpu();
                woke = self.publish_trees(rt, replies);
                self.cpu.record(Instant::now(), thread_cpu().saturating_sub(render_started));
            }
            if !actions.is_empty() {
                woke |= replies.send(ShellReply::Actions(actions)).is_ok();
            }
            if woke {
                wake();
            }
        }
    }

    /// How long to sleep: until the earliest timer deadline, deferred render or async poll; `None` blocks for a message.
    /// While throttled (`render_at` is `Some`), never wake earlier than `render_at` for overdue timers or async polls.
    fn wait(&self, rt: &ShellRuntime) -> Option<Duration> {
        let now = Instant::now();
        if let Some(until) = self.render_at {
            return Some(until.saturating_duration_since(now));
        }
        let poll = rt.has_pending_async().then(|| now + ASYNC_POLL_INTERVAL);
        [rt.next_timer_deadline(), poll].into_iter().flatten().min().map(|at| at.saturating_duration_since(now))
    }

    fn handle(&mut self, rt: &mut ShellRuntime, req: ShellRequest, actions: &mut Vec<ModActionRequest>) {
        match req {
            ShellRequest::Settings(settings) => rt.set_settings(*settings),
            ShellRequest::Snapshot(snap) => self.snap = snap,
            ShellRequest::Mounts(mounts) => {
                rt.sync_mounts(&mounts, &self.snap);
                self.sent.retain(|k, _| mounts.iter().any(|m| m.mount_key == *k));
                self.mounts = mounts;
            }
            ShellRequest::Reload { mod_name, report } => match rt.reload_mod(&mod_name, &self.snap) {
                Ok(_) => self.restarted.push(mod_name),
                Err(e) if report => actions.push(ModActionRequest::Notify { title: mod_name, body: Some(e.to_string()), level: "error".into() }),
                Err(_) => {}
            },
            ShellRequest::Library(library) => rt.set_library(library),
            ShellRequest::Event { mount_key, handler, payload } | ShellRequest::Move { mount_key, handler, payload } => {
                actions.extend(rt.dispatch_event(&mount_key, handler, payload))
            }
            ShellRequest::InputValue { mount_key, state_id, value } => rt.set_input_value(&mount_key, &state_id, &value),
        }
    }

    /// Renders every mount (QuickJS runs only for dirty views or a new snapshot) and sends the trees that changed.
    fn publish_trees(&mut self, rt: &mut ShellRuntime, replies: &Sender<ShellReply>) -> bool {
        let mut sent_any = false;
        let restarted = std::mem::take(&mut self.restarted);
        for m in &self.mounts {
            let key = &m.mount_key;
            if restarted.contains(&m.mod_name) {
                sent_any |= replies.send(ShellReply::Restarted(key.clone())).is_ok();
            }
            let fresh = rt.render_block(key, &self.snap);
            let tree = match self.sent.get(key) {
                Some((t, _)) if Arc::ptr_eq(t, fresh) || t == fresh => Arc::clone(t),
                _ => Arc::clone(fresh),
            };
            let error = rt.mount_error(key).map(str::to_owned);
            if self.sent.get(key).is_some_and(|(t, e)| Arc::ptr_eq(t, &tree) && *e == error) {
                continue;
            }
            self.sent.insert(key.clone(), (Arc::clone(&tree), error.clone()));
            sent_any |= replies.send(ShellReply::Tree { mount_key: key.clone(), tree, error }).is_ok();
        }
        sent_any
    }
}
