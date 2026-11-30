pub mod agent_docs;
mod commands_catalog;
pub mod commands_registry;
pub mod compose;
mod compose_load;
pub mod config_home;
pub mod dts_orbis;
pub mod dts_ui;
pub mod hot_watch;
mod keymap_chord;
pub mod keymap_file;
mod layout_state;
pub mod layout_tree;
pub mod layout_v2;
mod layout_v2_ops;
mod layout_v2_types;
pub mod mod_manifest;
pub mod presets;
pub mod settings_file;
pub mod shared_state;
pub mod shipped_catalog;
pub mod shipped_sync;
pub mod theme_pack;
mod theme_pack_de;
mod theme_palette;
pub mod theme_tokens;
pub mod typings_gen;
pub mod virtual_node;
pub mod vm_sandbox;

pub use agent_docs::{render_agents_md, write_agent_docs};
pub use commands_registry::{
    COMMAND_CATALOG, CommandDescriptor, find_command, validate_command_call,
};
pub use compose::{ComposedWorkspace, ResolvedTheme, resolve_workspace};
pub use config_home::{
    HomePaths, OrbisHome, resolve_home_dir, resolve_home_dir_with, valid_slug, write_atomic,
};
pub use dts_orbis::{ORBIS_API_DTS, render_orbis_api_dts};
pub use dts_ui::{ORBIS_UI_DTS, render_orbis_ui_dts};
pub use hot_watch::{DeckHotWatcher, HomeChangeKind, HomeHotWatcher, classify_home_path};
pub use keymap_file::{
    KeyBindingAction, KeyScope, KeymapConfig, is_escape_hatch, load_keymap_or_last_good,
    normalize_chord, resolve_key_action,
};
pub use layout_tree::{DeckLayout, DockSide, LayoutNode, SlotKind, SplitDir, sanitize_slug};
pub use layout_v2::{
    BackgroundSpec, BlockContent, BorderSpec, DividerSpec, FloatingAlign, FloatingEdge,
    FloatingNode, LayoutClickBaseline, LayoutClickState, LayoutNodeV2, LayoutTree, NativeSlot,
    NodePadding, NodeProps, NodeSize, ShadowSpec, StackActive, TitlebarMode,
    load_layout_click_state, save_layout_click_state, studio_reference_layout_v2,
};
pub use mod_manifest::{
    CapabilitySpec, FsAccess, ModManifest, ModPlace, OverlayKind, OverlaySpec, PaletteEntry,
    load_mod_manifest,
};
pub use presets::{DeckBundle, DeckStore, builtin_decks, studio_reference_layout};
pub use settings_file::{
    AppearanceMode, CapabilityGrant, ModOverrides, UserSettings, ZOOM_MAX, ZOOM_MIN,
    load_settings_or_last_good, migrate_legacy_theme_id, save_settings_atomic,
};
pub use shared_state::{
    BackgroundWriter, MAX_SHARED_TOTAL_BYTES, MAX_SHARED_VALUE_BYTES, SharedStore, shared_entry_bytes,
};
pub use shipped_catalog::{SHIPPED_ASSETS, SHIPPED_THEMES, shipped_bytes};
pub use shipped_sync::{ShippedAsset, SyncReport, sync_shipped_workspace};
pub use theme_pack::{
    MiniPlayerOverride, SemanticColors, ThemeChrome, ThemeLayoutRef, ThemeMode, ThemeModsSpec,
    ThemePack, ThemePalette, ThemeTypography, ThemeWidgets,
};
pub use theme_tokens::{
    DeckTheme, ShaderMode, register_custom_font, register_deck_font, resolve_confined_font,
};
pub use typings_gen::{ORBIS_DECK_DTS, PREVIEW_STATE_JSON, export_orbis_deck_dts};
pub use virtual_node::{VirtualNode, is_safe_widget_command};
pub use vm_sandbox::{DeckSandbox, SANDBOX_MEMORY_LIMIT_BYTES, SANDBOX_TIMEOUT_MS, SandboxOutput};
