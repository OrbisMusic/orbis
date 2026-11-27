use crate::ai_engine::{no_redirect_client, read_response_bounded, validate_api_endpoint};
use crate::keychain;
use orbis_control::{CoreHandle, parse_slash_command};
use orbis_types::{MAX_PEQ_BANDS, OrbisCommand, OrbisResponse, PlaybackPolicy};
use serde::{Deserialize, Serialize};

const MAX_LLM_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantTier { Tier0Slash, Tier1LocalLlm, Tier2CloudByok }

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
    fn default() -> Self { Self { config: AssistantConfig::default() } }
}

#[derive(Serialize)]
struct ChatReq<'a> { model: &'a str, messages: Vec<ChatMsg<'a>>, temperature: f32 }
#[derive(Serialize)]
struct ChatMsg<'a> { role: &'a str, content: &'a str }
#[derive(Deserialize)]
struct ChatResp { choices: Vec<ChatChoice> }
#[derive(Deserialize)]
struct ChatChoice { message: ChatContent }
#[derive(Deserialize)]
struct ChatContent { content: String }

impl SonicAssistant {
    pub async fn handle_prompt(&self, core: &CoreHandle, input: &str) -> AssistantReply {
        let trimmed = input.trim();
        if let Some(cmd) = parse_slash_command(trimmed) {
            let resp = core.send(cmd).await;
            return AssistantReply {
                tier: AssistantTier::Tier0Slash,
                summary: format!("Executed {trimmed}"),
                response: Some(resp),
            };
        }

        if let Ok(cmd) = self.query_llm_for_command(&self.config.local_endpoint, &self.config.local_model, None, trimmed).await
            && let Some(safe) = guard_ai_command_strict(cmd)
        {
            let resp = core.send(safe).await;
            return AssistantReply {
                tier: AssistantTier::Tier1LocalLlm,
                summary: "Executed via Local LLM (Ollama/MLX)".into(),
                response: Some(resp),
            };
        }

        let provider = self.config.cloud_provider.clone();
        let key = tokio::task::spawn_blocking(move || keychain::load_api_key(&provider)).await.ok().flatten();
        if let Some(key) = key
            && let Ok(cmd) = self.query_llm_for_command(&self.config.cloud_endpoint, &self.config.cloud_model, Some(&key), trimmed).await
            && let Some(safe) = guard_ai_command_strict(cmd)
        {
            let resp = core.send(safe).await;
            return AssistantReply {
                tier: AssistantTier::Tier2CloudByok,
                summary: "Executed via Keychain Cloud BYOK".into(),
                response: Some(resp),
            };
        }

        let resp = core.send(OrbisCommand::Search { query: trimmed.to_string(), limit: 25 }).await;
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
        let url = validate_api_endpoint(endpoint).map_err(|e| anyhow::anyhow!(e))?;
        if bearer.is_some() && url.scheme() != "https" {
            anyhow::bail!("Cloud BYOK endpoint must use https:// when sending credentials");
        }
        let client = no_redirect_client(std::time::Duration::from_secs(4)).map_err(|e| anyhow::anyhow!(e))?;
        let sys = "Translate the user request into ONE JSON object matching OrbisCommand (e.g. {\"cmd\":\"search\",\"query\":\"jazz\",\"limit\":10} or {\"cmd\":\"apply_gear_profile\",\"profile_id\":\"late-night\"}). Output JSON only.";
        let body = ChatReq {
            model,
            messages: vec![ChatMsg { role: "system", content: sys }, ChatMsg { role: "user", content: prompt }],
            temperature: 0.0,
        };
        let mut req = client.post(url).json(&body);
        if let Some(key) = bearer { req = req.bearer_auth(key); }
        let resp = req.send().await?.error_for_status()?;
        let raw_body = read_response_bounded(resp, MAX_LLM_RESPONSE_BYTES).await.map_err(|e| anyhow::anyhow!(e))?;
        let parsed: ChatResp = serde_json::from_str(&raw_body)?;
        let raw = parsed.choices.first().map(|c| c.message.content.as_str()).unwrap_or("");
        let json_slice = extract_json_object(raw);
        Ok(serde_json::from_str::<OrbisCommand>(json_slice)?)
    }
}

pub fn extract_json_object(raw: &str) -> &str {
    raw.find('{')
        .and_then(|s| raw.rfind('}').filter(|&e| e >= s).map(|e| &raw[s..=e]))
        .unwrap_or(raw)
}

/// Strict allowlist for autonomous LLM-emitted commands — blocks destructive/host-mutating variants
/// (`ApplyGeneratedDeck`, `LoadIr`, `IngestTracks`, `StageTagEdits`, `SetQueue`, `SelectTarget`, `SwitchOutput`, `SetVolumeMode`, `SetCuration`, `SwitchEdition`).
pub fn guard_ai_command_strict(cmd: OrbisCommand) -> Option<OrbisCommand> {
    match cmd {
        OrbisCommand::Play
        | OrbisCommand::Pause
        | OrbisCommand::TogglePlay
        | OrbisCommand::Next
        | OrbisCommand::Prev
        | OrbisCommand::Seek { .. }
        | OrbisCommand::SetMute { .. }
        | OrbisCommand::ApplyGearProfile { .. }
        | OrbisCommand::QueryLens { .. }
        | OrbisCommand::SwitchDeck { .. }
        | OrbisCommand::ResetDeckSafe
        | OrbisCommand::GetSnapshot
        | OrbisCommand::GetLedger
        | OrbisCommand::GetMeter => Some(cmd),
        OrbisCommand::SetVolume { volume } => Some(OrbisCommand::SetVolume { volume: volume.min(100) }),
        OrbisCommand::PlayTrack { .. }
        | OrbisCommand::StartOrbitRadio { .. }
        | OrbisCommand::Search { .. }
        | OrbisCommand::ApplyDsp { .. } => Some(guard_ai_command(cmd)),
        _ => None,
    }
}

/// Clamps/hardens individual commands (used by `guard_ai_command_strict` and MCP tools).
pub fn guard_ai_command(cmd: OrbisCommand) -> OrbisCommand {
    match cmd {
        OrbisCommand::PlayTrack { track_id, .. } => {
            OrbisCommand::PlayTrack { track_id, policy: PlaybackPolicy::EnqueueNext }
        }
        OrbisCommand::StartOrbitRadio { seed_track_id, limit, .. } => OrbisCommand::StartOrbitRadio {
            seed_track_id,
            limit: limit.clamp(1, 25),
            policy: PlaybackPolicy::EnqueueNext,
        },
        OrbisCommand::Search { query, limit } => {
            OrbisCommand::Search { query, limit: if limit == 0 { 25 } else { limit.min(25) } }
        }
        OrbisCommand::StageTagEdits { mut patches, .. } => {
            patches.truncate(64);
            OrbisCommand::StageTagEdits { patches, dry_run: true }
        }
        OrbisCommand::ApplyDsp { mut config } => {
            config.bands.truncate(MAX_PEQ_BANDS);
            let mut sum_boost = 0.0_f64;
            for b in &mut config.bands {
                *b = b.clamped();
                if b.enabled && b.gain_db > 0.0 {
                    sum_boost += b.gain_db;
                }
            }
            let min_headroom = if sum_boost > 0.0 { -(sum_boost + 0.5).min(24.0) } else { 0.0 };
            let pre = if config.preamp_db.is_finite() { config.preamp_db } else { 0.0 };
            config.preamp_db = pre.clamp(-24.0, 0.0).min(min_headroom);
            OrbisCommand::ApplyDsp { config }
        }
        other => other,
    }
}
