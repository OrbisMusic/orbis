use crate::virtual_node::VirtualNode;
use rquickjs::{Context, Runtime};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Strict `8 MiB` heap ceiling and `16ms` per-tick CPU budget for sandboxed user/AI widgets.
pub const SANDBOX_MEMORY_LIMIT_BYTES: usize = 8 * 1024 * 1024;
pub const SANDBOX_TIMEOUT_MS: u64 = 16;

#[derive(Debug, Clone)]
pub struct SandboxOutput {
    pub node: VirtualNode,
    pub tripped: bool,
    pub error: Option<String>,
}

/// Capability-free QuickJS (`rquickjs`) widget sandbox.
/// Zero FS, zero network, zero timers; infinite loops & OOM trip cleanly into a safe `ErrorCard`.
pub struct DeckSandbox {
    memory_limit: usize,
    timeout: Duration,
}

impl Default for DeckSandbox {
    fn default() -> Self {
        Self::new(
            SANDBOX_MEMORY_LIMIT_BYTES,
            Duration::from_millis(SANDBOX_TIMEOUT_MS),
        )
    }
}

impl DeckSandbox {
    pub fn new(memory_limit: usize, timeout: Duration) -> Self {
        Self {
            memory_limit,
            timeout,
        }
    }

    /// Evaluates a widget script exposing `render(state)` -> JSON `VirtualNode`.
    pub fn render_widget(&self, script: &str, state_json: &str) -> SandboxOutput {
        let Ok(rt) = Runtime::new() else {
            return SandboxOutput {
                node: VirtualNode::error_card(
                    "Deck VM Error",
                    "Failed to initialize QuickJS runtime",
                ),
                tripped: true,
                error: Some("runtime init failed".into()),
            };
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
            return SandboxOutput {
                node: VirtualNode::error_card("Deck VM Error", "Failed to create sandbox context"),
                tripped: true,
                error: Some("context init failed".into()),
            };
        };

        let wrapped = format!(
            "(() => {{\n{script}\nif (typeof render !== 'function') {{ throw new Error('widget must define render(state)'); }}\nconst __state = {state_json};\nreturn JSON.stringify(render(__state));\n}})()"
        );

        let result: Result<String, String> = ctx.with(|ctx| {
            ctx.eval::<String, _>(wrapped).map_err(|err| {
                if timed_out.load(Ordering::Relaxed) {
                    format!("widget exceeded {}ms execution budget", budget.as_millis())
                } else {
                    format!("sandbox error: {err}")
                }
            })
        });

        match result {
            Ok(json) => match serde_json::from_str::<VirtualNode>(&json) {
                Ok(node) => SandboxOutput {
                    node,
                    tripped: false,
                    error: None,
                },
                Err(err) => SandboxOutput {
                    node: VirtualNode::error_card("Invalid Widget Tree", err.to_string()),
                    tripped: true,
                    error: Some(err.to_string()),
                },
            },
            Err(msg) => SandboxOutput {
                node: VirtualNode::error_card("Widget Isolated", msg.clone()),
                tripped: true,
                error: Some(msg),
            },
        }
    }
}
