use crate::host_bridge::{AsyncCompletion, AsyncOpKind, HostBridgeState, LibraryReader, ModActionRequest, PendingAsyncCall};
use crate::io_backend::{AsyncIoBackend, ExecOptions, FetchOptions};
use orbis_deck::{MAX_SHARED_TOTAL_BYTES, MAX_SHARED_VALUE_BYTES, ModManifest, UserSettings, shared_entry_bytes};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;
use std::time::Instant;

#[derive(Deserialize)]
struct RunPayload {
    name: String,
    #[serde(default)]
    args: Value,
}
#[derive(Deserialize)]
struct OpenOverlayPayload {
    mod_name: String,
    #[serde(default)]
    props: Value,
}
#[derive(Deserialize)]
struct CloseOverlayPayload {
    #[serde(default)]
    id: Option<String>,
}
#[derive(Deserialize)]
struct NotifyPayload {
    title: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default = "default_level")]
    level: String,
}
fn default_level() -> String {
    "info".into()
}
#[derive(Deserialize)]
struct SharedPayload {
    key: String,
    #[serde(default)]
    value: Value,
}
#[derive(Deserialize)]
struct FetchPayload {
    url: String,
    #[serde(default)]
    opts: FetchOptions,
}
#[derive(Deserialize)]
struct ReadPayload {
    path: String,
}
#[derive(Deserialize)]
struct WritePayload {
    path: String,
    content: String,
}
#[derive(Deserialize)]
struct ExecPayload {
    bin: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    opts: ExecOptions,
}

/// Host actions a mod may queue per frame; each one runs on the UI thread (some save settings with fsync).
const MAX_PENDING_ACTIONS: usize = 64;
const MAX_ACTION_PAYLOAD_BYTES: usize = 128 * 1024;
const MAX_ASYNC_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn push_host_action(st: &mut HostBridgeState, kind: &str, payload_json: &str) {
    if st.pending_actions.len() >= MAX_PENDING_ACTIONS || payload_json.len() > MAX_ACTION_PAYLOAD_BYTES {
        return;
    }
    match kind {
        "run" => {
            if let Ok(p) = serde_json::from_str::<RunPayload>(payload_json) {
                let args = if p.args.is_null() { Value::Object(Default::default()) } else { p.args };
                st.pending_actions.push(ModActionRequest::RunCommand { name: p.name, args });
            }
        }
        "open_overlay" => {
            if let Ok(p) = serde_json::from_str::<OpenOverlayPayload>(payload_json) {
                st.pending_actions.push(ModActionRequest::OpenOverlay { mod_name: p.mod_name, props: p.props });
            }
        }
        "close_overlay" => {
            if let Ok(p) = serde_json::from_str::<CloseOverlayPayload>(payload_json) {
                st.pending_actions.push(ModActionRequest::CloseOverlay { id: p.id });
            }
        }
        "notify" => {
            if let Ok(p) = serde_json::from_str::<NotifyPayload>(payload_json) {
                st.pending_actions.push(ModActionRequest::Notify { title: p.title, body: p.body, level: p.level });
            }
        }
        "set_shared" => {
            if let Ok(p) = serde_json::from_str::<SharedPayload>(payload_json) {
                // Overrides live outside the QuickJS heap until the next snapshot; same caps as shared.json.
                let size = shared_entry_bytes(&p.key, &p.value);
                let old = st.shared_overrides.get(&p.key).map_or(0, |v| shared_entry_bytes(&p.key, v));
                if size > MAX_SHARED_VALUE_BYTES || st.shared_override_bytes - old + size > MAX_SHARED_TOTAL_BYTES {
                    return;
                }
                st.shared_override_bytes = st.shared_override_bytes - old + size;
                st.shared_overrides.insert(p.key.clone(), p.value.clone());
                st.pending_actions.push(ModActionRequest::SetShared { key: p.key, value: p.value });
            }
        }
        _ => {}
    }
}

pub(crate) fn start_host_async(st: &mut HostBridgeState, id: u64, op: &str, payload_json: &str) -> Result<(), String> {
    if st.checking {
        let msg = format!("skipped async '{op}' during orbis check");
        crate::vm_bindings::push_capped(&mut st.check_warnings, msg.clone());
        return Err(msg);
    }
    // A `for(;;) fetch()` loop would otherwise spawn tasks until the app runs out of file descriptors,
    // and a reused id would orphan a running task that cancel_all_background_work can no longer abort.
    const MAX_PENDING_ASYNC: usize = 32;
    if st.pending_async.len() >= MAX_PENDING_ASYNC {
        return Err(format!("too many concurrent async calls (max {MAX_PENDING_ASYNC})"));
    }
    if st.pending_async.contains_key(&id) {
        return Err(format!("async call id {id} is already in use"));
    }
    if payload_json.len() > MAX_ASYNC_PAYLOAD_BYTES {
        return Err("async payload exceeds 2 MiB limit".into());
    }
    let library = st.services.library.clone();
    let Some(io) = st.services.io.clone() else {
        return Err("async I/O backend is not configured".into());
    };
    let kind = match op {
        "fetch" => AsyncOpKind::Fetch,
        "read_text" => AsyncOpKind::ReadText,
        "write_text" => AsyncOpKind::WriteText,
        "exec" => AsyncOpKind::Exec,
        "library" => AsyncOpKind::Library,
        _ => return Err(format!("unknown async op '{op}'")),
    };
    let tx = st.completion_tx.clone();
    let mod_name = st.manifest.name.clone();
    let manifest = st.manifest.clone();
    let shipped = st.services.shipped_verified;
    let settings = st.services.settings.clone();
    let payload = payload_json.to_string();
    let rt = io.runtime().clone();

    let handle = rt.spawn(async move {
        let result = if kind == AsyncOpKind::Library {
            read_library(library, &payload).await
        } else {
            run_async_op(io, kind, mod_name, manifest, shipped, settings, payload).await
        };
        let _ = tx.send(AsyncCompletion { id, result });
    });

    st.pending_async.insert(id, PendingAsyncCall { id, kind, started_at: Instant::now(), task: Some(handle) });
    Ok(())
}

async fn read_library(library: Option<LibraryReader>, payload: &str) -> Result<String, String> {
    let library = library.ok_or("the library is not open")?;
    let query = serde_json::from_str(payload).map_err(|e| e.to_string())?;
    Ok(library.read(query).await?.to_string())
}

async fn run_async_op(
    io: AsyncIoBackend,
    kind: AsyncOpKind,
    mod_name: String,
    manifest: ModManifest,
    shipped: bool,
    settings: UserSettings,
    payload: String,
) -> Result<String, String> {
    match kind {
        AsyncOpKind::Fetch => {
            let p: FetchPayload = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            let resp = io.fetch_async(&mod_name, &manifest, shipped, &settings, &p.url, p.opts).await.map_err(|e| e.to_string())?;
            serde_json::to_string(&resp).map_err(|e| e.to_string())
        }
        AsyncOpKind::ReadText => {
            let p: ReadPayload = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            let text = io.read_text_async(&mod_name, &manifest, shipped, &settings, Path::new(&p.path)).await.map_err(|e| e.to_string())?;
            serde_json::to_string(&text).map_err(|e| e.to_string())
        }
        AsyncOpKind::WriteText => {
            let p: WritePayload = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            io.write_text_async(&mod_name, &manifest, shipped, &settings, Path::new(&p.path), &p.content).await.map_err(|e| e.to_string())?;
            Ok(String::new())
        }
        AsyncOpKind::Exec => {
            let p: ExecPayload = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
            let out = io.exec_async(&mod_name, &manifest, shipped, &settings, &p.bin, &p.args, p.opts).await.map_err(|e| e.to_string())?;
            serde_json::to_string(&out).map_err(|e| e.to_string())
        }
        AsyncOpKind::Library => Err("the library is read elsewhere".into()),
    }
}
