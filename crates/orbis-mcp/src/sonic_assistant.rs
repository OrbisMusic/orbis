use crate::keychain;
use orbis_control::{CoreHandle, parse_slash_command};
use orbis_types::{OrbisCommand, OrbisResponse, PlaybackPolicy};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantTier {
    Tier0Slash,
    Tier1LocalLlm,
    Tier2CloudByok,
}

#[derive(Debug, Clone)]
pub struct AssistantReply {
    pub tier: AssistantTier,
    pub summary: String,
    pub response: Option<OrbisResponse>,
}

#[derive(Debug, Clone)]
pub struct AssistantConfig {
    pub local_endpoint: String,
    pub local_model: String,
    pub cloud_endpoint: String,
    pub cloud_model: String,
    pub cloud_provider: String,
}

impl Default for AssistantConfig {
    fn default() -> Self {
        Self {
            local_endpoint: "http://127.0.0.1:11434/v1/chat/completions".into(),
            local_model: "qwen2.5:7b".into(),
            cloud_endpoint: "https://api.openai.com/v1/chat/completions".into(),
            cloud_model: "gpt-4o-mini".into(),
            cloud_provider: "openai".into(),
        }
    }
}

/// 3-Tier `Cmd+K` Sonic Assistant:
/// Tier-0 `< 1ms` `/slash` parser -> Tier-1 Local Ollama/MLX -> Tier-2 Keychain Cloud BYOK.
pub struct SonicAssistant {
    pub config: AssistantConfig,
}

impl Default for SonicAssistant {
    fn default() -> Self {
        Self {
            config: AssistantConfig::default(),
        }
    }
}

#[derive(Serialize)]
struct ChatReq<'a> {
    model: &'a str,
    messages: Vec<ChatMsg<'a>>,
    temperature: f32,
}

#[derive(Serialize)]
struct ChatMsg<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResp {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatContent,
}

#[derive(Deserialize)]
struct ChatContent {
    content: String,
}

impl SonicAssistant {
    pub async fn handle_prompt(&self, core: &CoreHandle, input: &str) -> AssistantReply {
        let trimmed = input.trim();
        // Tier-0: instant deterministic `/slash` parser (< 1ms, zero LLM).
        if let Some(cmd) = parse_slash_command(trimmed) {
            let resp = core.send(cmd).await;
            return AssistantReply {
                tier: AssistantTier::Tier0Slash,
                summary: format!("Executed {trimmed}"),
                response: Some(resp),
            };
        }

        // Tier-1: Local Ollama/MLX OpenAI-compatible server.
        if let Ok(cmd) = self
            .query_llm_for_command(
                &self.config.local_endpoint,
                &self.config.local_model,
                None,
                trimmed,
            )
            .await
        {
            let resp = core.send(guard_ai_command(cmd)).await;
            return AssistantReply {
                tier: AssistantTier::Tier1LocalLlm,
                summary: "Executed via Local LLM (Ollama/MLX)".into(),
                response: Some(resp),
            };
        }

        // Tier-2: Cloud BYOK using key stored strictly in macOS Keychain.
        if let Some(key) = keychain::load_api_key(&self.config.cloud_provider)
            && let Ok(cmd) = self
                .query_llm_for_command(
                    &self.config.cloud_endpoint,
                    &self.config.cloud_model,
                    Some(&key),
                    trimmed,
                )
                .await
        {
            let resp = core.send(guard_ai_command(cmd)).await;
            return AssistantReply {
                tier: AssistantTier::Tier2CloudByok,
                summary: "Executed via Keychain Cloud BYOK".into(),
                response: Some(resp),
            };
        }

        // Graceful offline fallback: run local fuzzy search across library.
        let resp = core
            .send(OrbisCommand::Search {
                query: trimmed.to_string(),
                limit: 25,
            })
            .await;
        AssistantReply {
            tier: AssistantTier::Tier0Slash,
            summary: format!("Local search for \"{trimmed}\""),
            response: Some(resp),
        }
    }

    async fn query_llm_for_command(
        &self,
        endpoint: &str,
        model: &str,
        bearer: Option<&str>,
        prompt: &str,
    ) -> anyhow::Result<OrbisCommand> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .build()?;
        let sys = "Translate the user request into ONE JSON object matching OrbisCommand (e.g. {\"cmd\":\"search\",\"query\":\"jazz\",\"limit\":10} or {\"cmd\":\"apply_gear_profile\",\"profile_id\":\"late-night\"}). Output JSON only.";
        let body = ChatReq {
            model,
            messages: vec![
                ChatMsg {
                    role: "system",
                    content: sys,
                },
                ChatMsg {
                    role: "user",
                    content: prompt,
                },
            ],
            temperature: 0.0,
        };
        let mut req = client.post(endpoint).json(&body);
        if let Some(key) = bearer {
            req = req.bearer_auth(key);
        }
        let resp: ChatResp = req.send().await?.error_for_status()?.json().await?;
        let raw = resp
            .choices
            .first()
            .map(|c| c.message.content.as_str())
            .unwrap_or("");
        let json_slice = extract_json_object(raw);
        Ok(serde_json::from_str::<OrbisCommand>(json_slice)?)
    }
}

pub fn extract_json_object(raw: &str) -> &str {
    raw.find('{')
        .and_then(|s| raw.rfind('}').filter(|&e| e >= s).map(|e| &raw[s..=e]))
        .unwrap_or(raw)
}

/// Hard safety guard on LLM-emitted commands: never interrupt active playback or write tags without dry_run.
pub fn guard_ai_command(cmd: OrbisCommand) -> OrbisCommand {
    match cmd {
        OrbisCommand::PlayTrack { track_id, .. } => OrbisCommand::PlayTrack {
            track_id,
            policy: PlaybackPolicy::EnqueueNext,
        },
        OrbisCommand::StartOrbitRadio {
            seed_track_id,
            limit,
            ..
        } => OrbisCommand::StartOrbitRadio {
            seed_track_id,
            limit: limit.clamp(1, 25),
            policy: PlaybackPolicy::EnqueueNext,
        },
        OrbisCommand::Search { query, limit } => OrbisCommand::Search {
            query,
            limit: if limit == 0 { 25 } else { limit.min(25) },
        },
        OrbisCommand::StageTagEdits { patches, .. } => OrbisCommand::StageTagEdits {
            patches,
            dry_run: true,
        },
        OrbisCommand::ApplyDsp { mut config } => {
            let mut max_boost = 0.0_f64;
            for b in &mut config.bands {
                b.gain_db = b.gain_db.clamp(-15.0, 15.0);
                b.freq_hz = b.freq_hz.clamp(20.0, 20_000.0);
                b.q = b.q.clamp(0.1, 18.0);
                if b.enabled && b.gain_db > max_boost {
                    max_boost = b.gain_db;
                }
            }
            let min_headroom = if max_boost > 0.0 {
                -(max_boost + 0.5)
            } else {
                0.0
            };
            config.preamp_db = config.preamp_db.clamp(-24.0, 0.0).min(min_headroom);
            OrbisCommand::ApplyDsp { config }
        }
        other => other,
    }
}
