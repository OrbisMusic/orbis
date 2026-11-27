mod commands_catalog;
pub mod commands_registry;
pub mod config_home;
pub mod hot_watch;
mod keymap_chord;
pub mod keymap_file;
pub mod layout_tree;
pub mod mod_manifest;
pub mod presets;
pub mod settings_file;
pub mod shared_state;
pub mod shipped_sync;
pub mod theme_tokens;
pub mod typings_gen;
pub mod virtual_node;
pub mod vm_sandbox;

pub use commands_registry::{
    COMMAND_CATALOG, CommandDescriptor, find_command, validate_command_call,
};
pub use config_home::{
    HomePaths, OrbisHome, resolve_home_dir, resolve_home_dir_with, valid_slug, write_atomic,
};
pub use hot_watch::DeckHotWatcher;
pub use keymap_file::{
    KeyBindingAction, KeyScope, KeymapConfig, is_escape_hatch, load_keymap_or_last_good,
    normalize_chord, resolve_key_action,
};
pub use layout_tree::{DeckLayout, DockSide, LayoutNode, SlotKind, SplitDir, sanitize_slug};
pub use mod_manifest::{
    CapabilitySpec, FsAccess, ModManifest, ModPlace, OverlayKind, OverlaySpec, PaletteEntry,
    load_mod_manifest,
};
pub use presets::{DeckBundle, DeckStore, builtin_decks, studio_reference_layout};
pub use settings_file::{
    AppearanceMode, CapabilityGrant, ModOverrides, UserSettings, ZOOM_MAX, ZOOM_MIN,
    load_settings_or_last_good, migrate_legacy_theme_id, save_settings_atomic,
};
pub use shared_state::SharedStore;
pub use shipped_sync::{ShippedAsset, SyncReport, sync_shipped_workspace};
pub use theme_tokens::{DeckTheme, ShaderMode, register_custom_font};
pub use typings_gen::{ORBIS_DECK_DTS, export_orbis_deck_dts};
pub use virtual_node::VirtualNode;
pub use vm_sandbox::{DeckSandbox, SANDBOX_MEMORY_LIMIT_BYTES, SANDBOX_TIMEOUT_MS, SandboxOutput};
