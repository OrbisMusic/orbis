use crate::virtual_node::VirtualNode;
use rquickjs::{Context, Runtime};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Strict `8 MiB` heap ceiling and `16ms` per-tick CPU budget for sandboxed user/AI widgets.
pub const SANDBOX_MEMORY_LIMIT_BYTES: usize = 8 * 1024 * 1024;
pub const SANDBOX_TIMEOUT_MS: u64 = 16;
const MAX_SCRIPT_BYTES: usize = 64 * 1024;
const MAX_STATE_JSON_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_JSON_BYTES: usize = 64 * 1024;
const HARDEN_FUNCTION_CTORS: &str = "for (const p of [function(){}, async function(){}, function*(){}, async function*(){}].map(Object.getPrototypeOf)) { Object.defineProperty(p, 'constructor', { value: undefined, writable: false, configurable: false }); Object.freeze(p); }";

#[derive(Debug, Clone)]
pub struct SandboxOutput {
    pub node: VirtualNode,
    pub tripped: bool,
    pub error: Option<String>,
}

impl Default for SandboxOutput {
    fn default() -> Self {
        Self { node: VirtualNode::Flex { direction: String::new(), gap: 0.0, children: Vec::new() }, tripped: false, error: None }
    }
}

/// Capability-free QuickJS (`rquickjs`) widget sandbox.
/// Zero FS, zero network, zero timers; strips BigInt/eval/Function/Proxy and bounds tree size/commands.
pub struct DeckSandbox {
    memory_limit: usize,
    timeout: Duration,
}

impl Default for DeckSandbox {
    fn default() -> Self {
        Self::new(SANDBOX_MEMORY_LIMIT_BYTES, Duration::from_millis(SANDBOX_TIMEOUT_MS))
    }
}

impl DeckSandbox {
    pub fn new(memory_limit: usize, timeout: Duration) -> Self {
        Self { memory_limit, timeout }
    }

    /// Evaluates a widget script exposing `render(state)` -> sanitized JSON `VirtualNode`.
    pub fn render_widget(&self, script: &str, state_json: &str) -> SandboxOutput {
        if script.len() > MAX_SCRIPT_BYTES {
            return err_out("Widget Rejected", format!("script exceeds {MAX_SCRIPT_BYTES} bytes"));
        }
        if state_json.len() > MAX_STATE_JSON_BYTES {
            return err_out("Widget Rejected", format!("state exceeds {MAX_STATE_JSON_BYTES} bytes"));
        }
        let Ok(rt) = Runtime::new() else {
            return err_out("Deck VM Error", "Failed to initialize QuickJS runtime");
        };
        rt.set_memory_limit(self.memory_limit);
        rt.set_max_stack_size(256 * 1024);

        let started = Instant::now();
        let budget = self.timeout;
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

        let Ok(ctx) = Context::full(&rt) else {
            return err_out("Deck VM Error", "Failed to create sandbox context");
        };

        let result: Result<String, String> = ctx.with(|ctx| {
            let globals = ctx.globals();
            for blocked in ["BigInt", "eval", "Function", "Proxy", "Reflect", "Promise", "performance", "WeakRef"] {
                let _ = globals.remove(blocked);
            }
            // Removing the globals is not enough: `(()=>{}).constructor` reaches Function (and async/generator variants).
            ctx.eval::<(), _>(HARDEN_FUNCTION_CTORS).map_err(|e| format!("sandbox hardening failed: {e}"))?;
            let parsed_state = ctx
                .json_parse(state_json)
                .map_err(|e| format!("invalid widget state JSON: {e}"))?;
            globals
                .set("__orbis_state", parsed_state)
                .map_err(|e| format!("sandbox state bind failed: {e}"))?;

            // The widget is its own script so it cannot close the wrapper and run code outside it.
            let script_eval = ctx.eval::<(), _>(format!("\"use strict\";\n{script}"));
            let wrapped = format!(
                "(() => {{\n\"use strict\";\nif (typeof render !== 'function') {{ throw new Error('widget must define render(state)'); }}\nconst __out = JSON.stringify(render(globalThis.__orbis_state));\nif (typeof __out !== 'string' || __out.length > {MAX_OUTPUT_JSON_BYTES}) {{ throw new Error('widget output exceeds byte limit'); }}\nreturn __out;\n}})()"
            );
            script_eval.and_then(|()| ctx.eval::<String, _>(wrapped)).map_err(|err| {
                if timed_out.load(Ordering::Relaxed) {
                    format!("widget exceeded {}ms execution budget", budget.as_millis())
                } else {
                    format!("sandbox error: {err}")
                }
            })
        });

        match result {
            Ok(json) if json.len() <= MAX_OUTPUT_JSON_BYTES => match serde_json::from_str::<VirtualNode>(&json) {
                Ok(node) => match node.sanitize() {
                    Ok(clean) => SandboxOutput { node: clean, tripped: false, error: None },
                    Err(msg) => err_out("Widget Isolated", msg),
                },
                Err(err) => err_out("Invalid Widget Tree", err.to_string()),
            },
            Ok(_) => err_out("Widget Isolated", "widget output exceeds byte limit"),
            Err(msg) => err_out("Widget Isolated", msg),
        }
    }
}

fn err_out(title: &str, detail: impl Into<String>) -> SandboxOutput {
    let msg = detail.into();
    SandboxOutput { node: VirtualNode::error_card(title, msg.clone()), tripped: true, error: Some(msg) }
}
