//! Persistent QuickJS UI DSL specification, capability enforcer, async Tokio I/O, and 120Hz clock.

pub mod anim;
pub mod capabilities;
pub mod io_backend;
mod io_ops;
mod path_guard;
pub mod spec;
pub mod style;

pub use anim::{
    AnimClock, AnimProp, AnimSample, AnimSpec, FRAME_INTERVAL_120HZ, TARGET_REFRESH_HZ,
    tree_has_live_motion,
};
pub use capabilities::{CapError, CapabilityEnforcer, is_shipped_mod_verified};
pub use io_backend::{
    AsyncIoBackend, DEFAULT_IO_TIMEOUT_MS, ExecOptions, ExecResult, FetchOptions, FetchResponse,
    MAX_EXEC_OUTPUT_BYTES, MAX_FETCH_BODY_BYTES, MAX_IO_TIMEOUT_MS, MAX_TEXT_FILE_BYTES,
};
pub use spec::{EventSpec, UiNodeKind, UiNodeSpec};
pub use style::{GradientSpec, StyleSpec, resolve_color};
