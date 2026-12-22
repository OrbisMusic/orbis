//! Persistent QuickJS UI DSL specification, capability enforcer, async Tokio I/O, and 120Hz clock.

pub mod anim;
pub mod canvas;
pub mod capabilities;
pub mod checker;
mod checker_json;
pub mod error;
pub mod host_bridge;
pub mod io_backend;
mod io_ops;
pub mod module_loader;
mod path_guard;
pub mod runtime;
mod runtime_ops;
mod runtime_thread;
mod shell_budget;
mod snapshot_sections;
pub mod spec;
mod storage;
pub mod style;
mod thread_cpu;
mod vm_async;
mod vm_bindings;
mod vm_exec;
pub mod vm_instance;
mod vm_ops;

pub use anim::{
    AnimClock, AnimProp, AnimSample, AnimSpec, AudioLevels, Ease, FRAME_INTERVAL_120HZ, LevelSource, TARGET_REFRESH_HZ, Wave, node_motion, tree_has_live_motion,
};
pub use canvas::{CanvasOp, CanvasOps, Ink, Num, PaintSpec, SpectrumLook, ops_motion, visit_ops};
pub use capabilities::{CapError, CapabilityEnforcer, is_shipped_mod_verified};
pub use checker::{CheckReport, check_path};
pub use error::{Error, Result};
pub use host_bridge::{AsyncOpKind, LibraryReader, ModActionRequest, ModTimer, ModVmServices, OrbisHostSnapshot, PendingAsyncCall, SNAPSHOT_ROWS};
pub use io_backend::{
    AsyncIoBackend, DEFAULT_IO_TIMEOUT_MS, ExecOptions, ExecResult, FetchOptions, FetchResponse, MAX_EXEC_OUTPUT_BYTES, MAX_FETCH_BODY_BYTES,
    MAX_IO_TIMEOUT_MS, MAX_TEXT_FILE_BYTES,
};
pub use module_loader::{JS_PRELUDE_ORBIS, JS_PRELUDE_UI, ModModuleLoader, ModModuleResolver};
pub use runtime::{ModMountSpec, ShellRuntime};
pub use runtime_thread::{ShellReply, ShellRequest, ShellThread};
pub use shell_budget::{CPU_CAP, CPU_WINDOW, MAX_LIVE_VMS, TOTAL_HEAP_LIMIT_BYTES};
pub use spec::{EventSpec, ScrollTo, SvgMarkup, UiNodeKind, UiNodeSpec};
pub use style::{GradientSpec, PercentSpec, ShadowLayer, StyleSpec, resolve_color};
pub use vm_instance::{ModVmInstance, SHELL_CLOSE_BUDGET_MS, SHELL_HEAP_LIMIT_BYTES, SHELL_RENDER_BUDGET_MS};
