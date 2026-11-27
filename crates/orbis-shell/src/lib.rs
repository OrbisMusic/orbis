//! Persistent QuickJS UI DSL specification, semantic styling, and 120Hz animation clock.

pub mod anim;
pub mod spec;
pub mod style;

pub use anim::{
    AnimClock, AnimProp, AnimSample, AnimSpec, FRAME_INTERVAL_120HZ, TARGET_REFRESH_HZ,
    tree_has_live_motion,
};
pub use spec::{EventSpec, UiNodeKind, UiNodeSpec};
pub use style::{GradientSpec, StyleSpec, resolve_color};
