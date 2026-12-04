mod actions;
mod artwork_tab;
mod drawer;
mod drawer_chrome;
mod extended_tab;
mod online_actions;
mod online_tab;
mod phase2_state;
mod selection;
mod state;
mod tags_tab;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
mod tools_actions;
mod tools_quick_tab;
mod tools_state;
mod tools_tab;

pub use drawer::render_tag_inspector_drawer;
pub use state::{ActiveJobScope, FieldBufState, InspectorFocus, InspectorTab, SelectionState, TagInspectorState};
