//! The play queue held in memory (`QueueModel`, today's Vec rules, a million 16-byte catalog rows) and persisted by
//! `QueueStore`.

mod edits;
mod model;
mod persist;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub use model::{QueueEntry, QueueModel};
pub use persist::QueueStore;
pub(crate) use persist::{QueueSave, SAVE_BATCH};
