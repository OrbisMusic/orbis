pub mod ai_api_stream;
pub mod ai_cli_runner;
pub mod ai_engine;
pub mod ai_guard;
mod ai_http;
pub mod ai_models;
pub mod ai_runtime;
pub mod deck_tool;
pub mod http_transport;
pub mod keychain;
pub mod lyrics_fetch;
pub mod mcp_server;
pub mod metadata_gen;
pub mod metadata_online;
mod metadata_parse;
pub mod prompts;
pub mod resources;
pub mod tools;
pub mod updater;
mod updater_install;
pub mod voice_ptt;
mod voice_whisper;

pub use deck_tool::apply_generated_deck_safe;
pub use http_transport::{serve_http_mcp, serve_http_mcp_with_token};
pub use mcp_server::OrbisMcpServer;
pub use prompts::{McpPromptDef, builtin_prompts, render_prompt_messages};
pub use resources::{
    URI_ACTIVE_DECK, URI_FIDELITY_LEDGER, URI_NOW_PLAYING, URI_QUEUE, list_resources, read_resource,
};
pub use ai_guard::{guard_ai_command, guard_ai_command_strict};
pub use voice_ptt::{
    PttBackend, PttIsolationReport, VoicePttController, encode_pcm16_wav, record_isolated_wav,
    select_isolated_input_device, validate_ptt_input_isolation,
};
