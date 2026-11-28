use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum AiEngineMode {
    #[default]
    Auto,
    Cli,
    Api,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum AiCliKind {
    ClaudeCode,
    Agy,
    Codex,
    DeepSeek,
}

impl AiCliKind {
    pub const ALL: [Self; 4] = [Self::ClaudeCode, Self::Agy, Self::Codex, Self::DeepSeek];

    pub fn id(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
            Self::DeepSeek => "deepseek",
        }
    }

    pub fn binary(self) -> &'static str {
        self.id()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Agy => "AGY",
            Self::Codex => "OpenAI Codex",
            Self::DeepSeek => "DeepSeek CLI",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, Hash)]
pub enum AiApiProvider {
    #[default]
    Anthropic,
    OpenAi,
    DeepSeek,
    Gemini,
    Custom,
}

impl AiApiProvider {
    pub const ALL: [Self; 5] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::DeepSeek,
        Self::Gemini,
        Self::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::DeepSeek => "deepseek",
            Self::Gemini => "gemini",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Anthropic => "Claude API",
            Self::OpenAi => "OpenAI / Codex",
            Self::DeepSeek => "DeepSeek",
            Self::Gemini => "Gemini",
            Self::Custom => "Custom API",
        }
    }

    pub fn default_endpoint(self) -> &'static str {
        match self {
            Self::Anthropic => "https://api.anthropic.com/v1/messages",
            Self::OpenAi => "https://api.openai.com/v1/chat/completions",
            Self::DeepSeek => "https://api.deepseek.com/v1/chat/completions",
            Self::Gemini => {
                "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
            }
            Self::Custom => "http://127.0.0.1:11434/v1/chat/completions",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::Anthropic => "claude-sonnet-4-20250514",
            Self::OpenAi => "gpt-4o-mini",
            Self::DeepSeek => "deepseek-chat",
            Self::Gemini => "gemini-2.5-flash",
            Self::Custom => "qwen2.5:7b",
        }
    }

    pub fn env_var(self) -> &'static str {
        match self {
            Self::Anthropic => "ANTHROPIC_API_KEY",
            Self::OpenAi => "OPENAI_API_KEY",
            Self::DeepSeek => "DEEPSEEK_API_KEY",
            Self::Gemini => "GEMINI_API_KEY",
            Self::Custom => "ORBIS_AI_API_KEY",
        }
    }

    pub fn keychain_account(self) -> &'static str {
        match self {
            Self::Anthropic => "ai-api-anthropic",
            Self::OpenAi => "ai-api-openai",
            Self::DeepSeek => "ai-api-deepseek",
            Self::Gemini => "ai-api-gemini",
            Self::Custom => "ai-api-custom",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AiCliModelPref {
    pub model_id: String,
    pub display_name: String,
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AiEngineConfig {
    pub mode: AiEngineMode,
    pub preferred_cli: Option<AiCliKind>,
    pub cli_models: BTreeMap<String, AiCliModelPref>,
    pub api_provider: AiApiProvider,
    pub api_endpoint: String,
    pub api_model: String,
}

impl Default for AiEngineConfig {
    fn default() -> Self {
        Self {
            mode: AiEngineMode::Auto,
            preferred_cli: None,
            cli_models: BTreeMap::new(),
            api_provider: AiApiProvider::Anthropic,
            api_endpoint: String::new(),
            api_model: String::new(),
        }
    }
}

impl AiEngineConfig {
    pub fn effective_endpoint(&self) -> &str {
        let trimmed = self.api_endpoint.trim();
        if trimmed.is_empty() {
            self.api_provider.default_endpoint()
        } else {
            trimmed
        }
    }

    pub fn effective_model(&self) -> &str {
        let trimmed = self.api_model.trim();
        if trimmed.is_empty() {
            self.api_provider.default_model()
        } else {
            trimmed
        }
    }

    pub fn cli_model(&self, kind: AiCliKind) -> Option<&AiCliModelPref> {
        self.cli_models
            .get(kind.id())
            .filter(|m| !m.model_id.trim().is_empty())
    }

    pub fn set_cli_model(
        &mut self,
        kind: AiCliKind,
        model_id: String,
        display_name: String,
        effort: Option<String>,
    ) {
        self.cli_models.insert(
            kind.id().to_string(),
            AiCliModelPref {
                model_id,
                display_name,
                effort,
            },
        );
    }
}
