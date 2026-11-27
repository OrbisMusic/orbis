pub mod ai_cli_runner;
pub mod ai_engine;
pub mod ai_runtime;
pub mod deck_tool;
pub mod http_transport;
pub mod keychain;
pub mod mcp_server;
pub mod prompts;
pub mod resources;
pub mod sonic_assistant;
pub mod tools;
pub mod voice_ptt;

pub use deck_tool::apply_generated_deck_safe;
pub use http_transport::{serve_http_mcp, serve_http_mcp_with_token};
pub use mcp_server::OrbisMcpServer;
pub use prompts::{McpPromptDef, builtin_prompts, render_prompt_messages};
pub use resources::{
    URI_ACTIVE_DECK, URI_FIDELITY_LEDGER, URI_NOW_PLAYING, URI_QUEUE, list_resources, read_resource,
};
pub use sonic_assistant::{AssistantConfig, AssistantReply, AssistantTier, SonicAssistant, guard_ai_command};
pub use voice_ptt::{PttBackend, PttIsolationReport, VoicePttController, validate_ptt_input_isolation};
