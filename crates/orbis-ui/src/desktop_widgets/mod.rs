//! Live Orbis widgets pinned to the macOS desktop (one GPUI window per widget).

pub mod edit_mode;
pub mod gallery;
pub mod grid;
pub mod host;
pub mod kinds;
pub mod lifecycle;
pub mod manager;
pub mod model;
pub mod skin;
pub mod store;
pub mod window_ctl;

pub use manager::DesktopWidgets;

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
