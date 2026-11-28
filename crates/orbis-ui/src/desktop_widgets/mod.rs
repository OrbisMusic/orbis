//! Live Orbis widgets pinned to the macOS desktop (one GPUI window per widget).

pub mod grid;
pub mod model;
pub mod store;

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
