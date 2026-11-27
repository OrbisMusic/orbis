pub mod config_home;
pub mod hot_watch;
pub mod layout_tree;
pub mod presets;
pub mod shared_state;
pub mod shipped_sync;
pub mod theme_tokens;
pub mod typings_gen;
pub mod virtual_node;
pub mod vm_sandbox;

pub use config_home::{
    HomePaths, OrbisHome, resolve_home_dir, resolve_home_dir_with, valid_slug, write_atomic,
};
pub use hot_watch::DeckHotWatcher;
pub use layout_tree::{DeckLayout, DockSide, LayoutNode, SlotKind, SplitDir, sanitize_slug};
pub use presets::{DeckBundle, DeckStore, builtin_decks, studio_reference_layout};
pub use shared_state::SharedStore;
pub use shipped_sync::{ShippedAsset, SyncReport, sync_shipped_workspace};
pub use theme_tokens::{DeckTheme, ShaderMode, register_custom_font, register_deck_font, resolve_confined_font};
pub use typings_gen::{ORBIS_DECK_DTS, export_orbis_deck_dts};
pub use virtual_node::{VirtualNode, is_safe_widget_command};
pub use vm_sandbox::{DeckSandbox, SANDBOX_MEMORY_LIMIT_BYTES, SANDBOX_TIMEOUT_MS, SandboxOutput};
