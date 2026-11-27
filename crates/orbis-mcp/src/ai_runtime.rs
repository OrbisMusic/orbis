pub use crate::ai_cli_runner::{
    build_cli_invocation, build_mcp_register_command, call_cli_text, register_mcp_in_cli,
};
use crate::ai_engine::{
    ActiveBackend, DetectedCli, resolve_active_backend, resolve_provider_key, validate_api_endpoint,
};
use crate::sonic_assistant::{extract_json_object, guard_ai_command};
use orbis_control::{CoreHandle, parse_slash_command};
use orbis_types::{
    AiApiProvider, AiEngineConfig, AiEngineMode, LensResult, OrbisCommand, OrbisResponse,
    SearchHit,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct AiLiveContext {
    pub now_playing: Option<String>,
    pub audio_output: String,
    pub dsp_summary: String,
    pub library_summary: String,
    pub gear_profiles: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AiTurnOutput {
    pub backend_label: String,
    pub reply: String,
    pub executed_actions: Vec<String>,
    pub search_hits: Option<Vec<SearchHit>>,
    pub lens_result: Option<LensResult>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAiResponse {
    pub reply: String,
    pub actions: Vec<OrbisCommand>,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    reply: String,
    #[serde(default)]
    actions: Vec<Value>,
}

pub async fn call_api_text(
    provider: AiApiProvider,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user_prompt: &str,
    timeout: Duration,
) -> Result<String, String> {
    let url = validate_api_endpoint(endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic || url.path().trim_end_matches('/').ends_with("/messages");
    let client = reqwest::Client::builder().timeout(timeout).build().map_err(|e| e.to_string())?;
    let mut req = client.post(url);
    if is_anthropic {
        let key = api_key.ok_or_else(|| "Missing Anthropic API key".to_string())?;
        req = req
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({ "model": model, "max_tokens": 1024, "system": system, "messages": [{ "role": "user", "content": user_prompt }] }));
    } else {
        if let Some(key) = api_key { req = req.bearer_auth(key); }
        req = req.json(&json!({
            "model": model, "temperature": 0.2,
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user_prompt }]
        }));
    }
    let resp = req.send().await.map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let val: Value = resp.json().await.map_err(|e| format!("Invalid API response ({status}): {e}"))?;
    if !status.is_success() {
        let detail = val.pointer("/error/message").and_then(Value::as_str).unwrap_or("request rejected");
        return Err(format!("{} HTTP {}: {detail}", provider.label(), status.as_u16()));
    }
    extract_provider_text(&val, is_anthropic).ok_or_else(|| format!("{} returned empty text", provider.label()))
}

pub fn extract_provider_text(val: &Value, is_anthropic: bool) -> Option<String> {
    let text = if is_anthropic {
        val.get("content")?.as_array()?.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n")
    } else {
        val.pointer("/choices/0/message/content")?.as_str()?.to_string()
    };
    let clean = text.trim().to_string();
    if clean.is_empty() { None } else { Some(clean) }
}

pub fn parse_ai_response_json(raw: &str) -> ParsedAiResponse {
    let stripped = raw.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    let slice = extract_json_object(stripped);
    if let Ok(env) = serde_json::from_str::<Envelope>(slice)
        && (!env.reply.trim().is_empty() || !env.actions.is_empty())
    {
        let actions = env.actions.into_iter().filter_map(|v| serde_json::from_value::<OrbisCommand>(v).ok()).take(4).collect();
        return ParsedAiResponse { reply: env.reply.trim().to_string(), actions };
    }
    if let Ok(cmd) = serde_json::from_str::<OrbisCommand>(slice) {
        return ParsedAiResponse { reply: String::new(), actions: vec![cmd] };
    }
    ParsedAiResponse { reply: stripped.to_string(), actions: Vec::new() }
}

fn build_system_prompt(ctx: &AiLiveContext) -> String {
    let now = ctx.now_playing.as_deref().unwrap_or("Nothing playing");
    let gears = if ctx.gear_profiles.is_empty() { "studio-reference, late-night".into() } else { ctx.gear_profiles.join(", ") };
    format!(
        "You are Orbis Sonic Assistant, an audiophile AI inside Orbis Music.\n\
         LIVE STATE:\n- Now Playing: {now}\n- Output: {}\n- DSP: {}\n- Library: {}\n- Gear Profiles: {gears}\n\n\
         Respond with ONLY one JSON object: {{\"reply\":\"concise answer in user language\",\"actions\":[...]}}\n\
         Valid actions (optional, 0-3 items; use [] for pure Q&A):\n\
         - {{\"cmd\":\"play\"|\"pause\"|\"toggle_play\"|\"next\"|\"prev\"}}\n\
         - {{\"cmd\":\"set_volume\",\"volume\":0..100}} | {{\"cmd\":\"set_mute\",\"muted\":bool}}\n\
         - {{\"cmd\":\"play_track\",\"track_id\":\"...\",\"policy\":\"enqueue_next\"}}\n\
         - {{\"cmd\":\"start_orbit_radio\",\"seed_track_id\":\"...\",\"limit\":10,\"policy\":\"enqueue_next\"}}\n\
         - {{\"cmd\":\"apply_gear_profile\",\"profile_id\":\"...\"}}\n\
         - {{\"cmd\":\"apply_dsp\",\"config\":{{\"preset_name\":\"...\",\"preamp_db\":-2.5,\"crossfeed_enabled\":false,\"dither_24bit\":true,\"bands\":[{{\"freq_hz\":60,\"gain_db\":2.0,\"q\":0.8,\"enabled\":true}},{{\"freq_hz\":230,\"gain_db\":0.0,\"q\":1.0,\"enabled\":true}},{{\"freq_hz\":910,\"gain_db\":0.0,\"q\":1.1,\"enabled\":true}},{{\"freq_hz\":3600,\"gain_db\":-1.0,\"q\":1.2,\"enabled\":true}},{{\"freq_hz\":14000,\"gain_db\":1.0,\"q\":0.9,\"enabled\":true}}]}}}}\n\
         - {{\"cmd\":\"query_lens\",\"criteria\":{{\"include_genres\":[\"Jazz\"],\"exclude_formats\":[\"MP3\"],\"min_lra\":10.0,\"min_sample_rate\":44100,\"exclude_hidden\":true,\"online_only\":true,\"limit\":25}}}}\n\
         - {{\"cmd\":\"search\",\"query\":\"...\",\"limit\":12}} | {{\"cmd\":\"switch_deck\",\"deck_id\":\"studio-reference\"|\"analog-vu\"|\"compact-bar\"}}\n\
         Keep PEQ gains within [-15,15] dB with negative preamp <= -(max_boost+0.5) dB.",
        ctx.audio_output, ctx.dsp_summary, ctx.library_summary
    )
}

fn action_label(cmd: &OrbisCommand) -> String {
    match cmd {
        OrbisCommand::ApplyDsp { config } => format!("DSP: {}", config.preset_name),
        OrbisCommand::ApplyGearProfile { profile_id } => format!("Gear: {profile_id}"),
        OrbisCommand::StartOrbitRadio { limit, .. } => format!("Orbit Radio (+{limit})"),
        OrbisCommand::QueryLens { .. } => "Facet Lens".into(),
        OrbisCommand::Search { query, .. } => format!("Search: {query}"),
        OrbisCommand::PlayTrack { track_id, .. } => format!("Queue: {track_id}"),
        OrbisCommand::SetVolume { volume } => format!("Volume {volume}%"),
        OrbisCommand::SwitchDeck { deck_id } => format!("Deck: {deck_id}"),
        OrbisCommand::Play => "Play".into(),
        OrbisCommand::Pause => "Pause".into(),
        OrbisCommand::Next => "Next".into(),
        OrbisCommand::Prev => "Previous".into(),
        _ => "Action".into(),
    }
}

pub async fn run_ai_turn(
    core: &CoreHandle,
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    ctx: &AiLiveContext,
    input: &str,
) -> AiTurnOutput {
    let trimmed = input.trim();
    if let Some(cmd) = parse_slash_command(trimmed) {
        let resp = core.send(cmd).await;
        let search_hits = match resp { OrbisResponse::Search(h) => Some(h), _ => None };
        return AiTurnOutput { backend_label: "Slash".into(), reply: format!("Executed {trimmed}"), executed_actions: vec![trimmed.into()], search_hits, lens_result: None };
    }
    let sys = build_system_prompt(ctx);
    let key_pair = resolve_provider_key(cfg.api_provider);
    let active = resolve_active_backend(cfg, clis, key_pair.is_some());
    let mut llm_res: Option<(String, Result<String, String>)> = None;
    let mut primary_err: Option<(String, String)> = None;

    if let ActiveBackend::Cli(kind) = active
        && let Some(bin) = clis.iter().find(|c| c.kind == kind).and_then(|c| c.binary_path.clone())
    {
        let full = format!("{sys}\n\nUSER REQUEST:\n{trimmed}");
        let res = tokio::task::spawn_blocking(move || call_cli_text(kind, &bin, &full)).await.unwrap_or_else(|e| Err(e.to_string()));
        match res {
            Ok(out) => llm_res = Some((kind.label().into(), Ok(out))),
            Err(err) if cfg.mode == AiEngineMode::Cli => llm_res = Some((kind.label().into(), Err(err))),
            Err(err) => primary_err = Some((kind.label().into(), err)),
        }
    }
    if llm_res.is_none() && (matches!(active, ActiveBackend::Api(_)) || (cfg.mode == AiEngineMode::Auto && key_pair.is_some())) {
        let key = key_pair.as_ref().map(|(k, _)| k.as_str());
        let res = call_api_text(cfg.api_provider, cfg.effective_endpoint(), cfg.effective_model(), key, &sys, trimmed, Duration::from_secs(25)).await;
        llm_res = Some((cfg.api_provider.label().into(), res));
    }
    if llm_res.is_none() && cfg.mode == AiEngineMode::Auto {
        let res = call_api_text(AiApiProvider::Custom, AiApiProvider::Custom.default_endpoint(), AiApiProvider::Custom.default_model(), None, &sys, trimmed, Duration::from_secs(4)).await;
        if res.is_ok() { llm_res = Some(("Local LLM".into(), res)); }
    }
    if llm_res.is_none() && let Some((label, err)) = primary_err {
        llm_res = Some((label, Err(err)));
    }

    match llm_res {
        Some((label, Ok(raw))) => {
            let parsed = parse_ai_response_json(&raw);
            let (mut executed_actions, mut search_hits, mut lens_result) = (Vec::new(), None, None);
            for cmd in parsed.actions {
                let safe = guard_ai_command(cmd);
                executed_actions.push(action_label(&safe));
                match core.send(safe).await {
                    OrbisResponse::Search(h) => search_hits = Some(h),
                    OrbisResponse::Lens(l) => lens_result = Some(l),
                    _ => {}
                }
            }
            let reply = if parsed.reply.is_empty() && !executed_actions.is_empty() {
                format!("Executed: {}", executed_actions.join(" · "))
            } else { parsed.reply };
            AiTurnOutput { backend_label: label, reply, executed_actions, search_hits, lens_result }
        }
        Some((label, Err(err))) => AiTurnOutput {
            backend_label: label,
            reply: format!("AI error: {err}"),
            executed_actions: Vec::new(),
            search_hits: None,
            lens_result: None,
        },
        None => {
            let hits = match core.send(OrbisCommand::Search { query: trimmed.to_string(), limit: 25 }).await {
                OrbisResponse::Search(h) => Some(h),
                _ => None,
            };
            AiTurnOutput {
                backend_label: "Offline Search".into(),
                reply: format!("No AI Engine active — ran local fuzzy search for \"{trimmed}\""),
                executed_actions: Vec::new(),
                search_hits: hits,
                lens_result: None,
            }
        }
    }
}
