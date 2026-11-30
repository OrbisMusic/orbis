use crate::deck_tool::{generate_ui_deck, run_ui_command};
use crate::ai_guard::guard_ai_command;
use orbis_control::CoreHandle;
use orbis_types::{
    DspConfig, LensCriteria, MAX_PEQ_BANDS, OrbisCommand, OrbisResponse, PeqBand, PlaybackPolicy,
    TagPatch,
};
use serde_json::{Value, json};

pub fn tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "search_library",
            "description": "Typo-tolerant fuzzy search across tracks, albums, artists, works, and credits (limit <= 25 default, max 100).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 25 }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "query_facet_lens",
            "description": "Run multi-dimensional Facet Lens filters (+genres, -formats, min_lra, min_sample_rate, measured BPM range, measured keys) and return counts + matching track IDs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_genres": { "type": "array", "items": { "type": "string" } },
                    "exclude_formats": { "type": "array", "items": { "type": "string" } },
                    "min_lra": { "type": "number" },
                    "min_sample_rate": { "type": "integer" },
                    "min_bpm": { "type": "number" },
                    "max_bpm": { "type": "number" },
                    "keys": { "type": "array", "items": { "type": "string" }, "description": "Measured keys, spelled like \"A minor\" or \"C# major\" (sharps, no flats); any of them matches." },
                    "limit": { "type": "integer", "maximum": 100, "default": 25 }
                }
            }
        }),
        json!({
            "name": "control_playback",
            "description": "Control playback or queue a track. Defaults to EnqueueNext while playing so active music is never interrupted unless interrupt_current is explicitly true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["play", "pause", "toggle", "next", "prev", "play_track", "seek", "volume"] },
                    "track_id": { "type": "string" },
                    "seconds": { "type": "number" },
                    "volume": { "type": "integer", "minimum": 0, "maximum": 100 },
                    "interrupt_current": { "type": "boolean", "default": false }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "start_orbit_radio",
            "description": "Start acoustic similarity Orbit Radio from a seed track (excludes Hidden and offline tracks; defaults to EnqueueNext).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "seed_track_id": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 25, "default": 15 },
                    "interrupt_current": { "type": "boolean", "default": false }
                }
            }
        }),
        json!({
            "name": "configure_dsp_peq",
            "description": "Configure 64-bit Parametric EQ bands (clamped -15..+15 dB with automatic anti-clip preamp) or apply a Gear Profile.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile_id": { "type": "string" },
                    "preset_name": { "type": "string" },
                    "preamp_db": { "type": "number" },
                    "crossfeed_enabled": { "type": "boolean" },
                    "bands": { "type": "array", "items": { "type": "object" } },
                    "headspace": {
                        "type": "object",
                        "description": "HeadSpace spherical-head crossfeed shaping (used when crossfeed_enabled). All fields optional.",
                        "properties": {
                            "angle_deg": { "type": "number", "minimum": 10, "maximum": 120, "description": "Speaker spread; 60 = studio triangle" },
                            "amount": { "type": "number", "minimum": 0, "maximum": 1 },
                            "reflector": { "type": "number", "minimum": 0, "maximum": 1, "description": "Early room reflection level" },
                            "band_low": { "type": "number", "minimum": 0, "maximum": 1.5 },
                            "band_mid": { "type": "number", "minimum": 0, "maximum": 1.5 },
                            "band_high": { "type": "number", "minimum": 0, "maximum": 1.5 },
                            "treble_db": { "type": "number", "minimum": -6, "maximum": 6 },
                            "treble_hz": { "type": "number", "minimum": 2000, "maximum": 16000 },
                            "bass_db": { "type": "number", "minimum": -6, "maximum": 6 },
                            "bass_hz": { "type": "number", "minimum": 30, "maximum": 300 }
                        }
                    },
                    "dither": {
                        "type": "object",
                        "properties": {
                            "bits": { "type": "string", "enum": ["bits16", "bits20", "bits24"] },
                            "shaping": { "type": "string", "enum": ["off", "light", "psychoacoustic"] }
                        }
                    }
                }
            }
        }),
        json!({
            "name": "switch_edition",
            "description": "Switch the preferred mastering edition (CD, Hi-Res, DSD) for an album cluster.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cluster_key": { "type": "string" },
                    "edition_label": { "type": "string" }
                },
                "required": ["cluster_key", "edition_label"]
            }
        }),
        json!({
            "name": "stage_tag_edit",
            "description": "Stage metadata tag patches via lofty. Defaults to dry_run=true to preview diffs safely before writing files.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "patches": { "type": "array", "items": { "type": "object" } },
                    "dry_run": { "type": "boolean", "default": true }
                },
                "required": ["patches"]
            }
        }),
        json!({
            "name": "generate_ui_deck",
            "description": "Validate and activate a live Chameleon Orbis Deck (JSON layout, theme, and optional QuickJS sandboxed widget) cloned safely into personal user space.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": { "type": "string" },
                    "layout_json": { "type": "string" },
                    "theme_json": { "type": "string" },
                    "widget_js": { "type": "string" }
                },
                "required": ["slug", "layout_json"]
            }
        }),
        json!({
            "name": "run_ui_command",
            "description": "Run a COMMAND_CATALOG command (theme.*, layout.*, mod.*, overlay.*, window.*, app.*, playback.*) or read-only 'status' on the live Orbis window via ui.sock. See `orbis commands`.",
            "inputSchema": {
                "type": "object",
                "properties": { "command": { "type": "string" }, "args": { "type": "object" } },
                "required": ["command"]
            }
        }),
    ]
}

pub async fn dispatch_tool(core: &CoreHandle, name: &str, args: Value) -> OrbisResponse {
    match name {
        "search_library" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("").to_string();
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(25).min(100) as usize;
            core.send(OrbisCommand::Search { query, limit }).await
        }
        "query_facet_lens" => {
            let mut criteria: LensCriteria = serde_json::from_value(args).unwrap_or_default();
            criteria.exclude_hidden = true;
            criteria.online_only = true;
            criteria.limit = criteria.bounded_limit();
            core.send(OrbisCommand::QueryLens { criteria }).await
        }
        "control_playback" => {
            let action = args.get("action").and_then(Value::as_str).unwrap_or("");
            let interrupt = args.get("interrupt_current").and_then(Value::as_bool).unwrap_or(false);
            let policy = if interrupt { PlaybackPolicy::InterruptCurrent } else { PlaybackPolicy::EnqueueNext };
            let cmd = match action {
                "play" => OrbisCommand::Play,
                "pause" => OrbisCommand::Pause,
                "toggle" => OrbisCommand::TogglePlay,
                "next" => OrbisCommand::Next,
                "prev" => OrbisCommand::Prev,
                "seek" => {
                    let raw = args.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
                    let seconds = if raw.is_finite() { raw.clamp(0.0, 86_400.0) } else { 0.0 };
                    OrbisCommand::Seek { seconds }
                }
                // AI volume: the core caps the raise at +10 and leaves mute alone.
                "volume" => match args.get("volume").and_then(Value::as_u64) {
                    Some(v) => OrbisCommand::AiSetVolume { volume: v.min(100) as u8 },
                    None => return OrbisResponse::Error { code: "bad_args".into(), message: "volume action needs \"volume\" (0-100)".into() },
                },
                "play_track" => OrbisCommand::PlayTrack {
                    track_id: args.get("track_id").and_then(Value::as_str).unwrap_or("").to_string(),
                    policy,
                },
                _ => return OrbisResponse::Error { code: "bad_action".into(), message: format!("unknown action: {action}") },
            };
            core.send(cmd).await
        }
        "start_orbit_radio" => {
            let seed = args.get("seed_track_id").and_then(Value::as_str).unwrap_or("").to_string();
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15).min(25) as usize;
            let interrupt = args.get("interrupt_current").and_then(Value::as_bool).unwrap_or(false);
            let policy = if interrupt { PlaybackPolicy::InterruptCurrent } else { PlaybackPolicy::EnqueueNext };
            core.send(OrbisCommand::StartOrbitRadio { seed_track_id: seed, limit, policy }).await
        }
        "configure_dsp_peq" => {
            if let Some(pid) = args.get("profile_id").and_then(Value::as_str) {
                return core.send(OrbisCommand::ApplyGearProfile { profile_id: pid.to_string() }).await;
            }
            let mut bands: Vec<PeqBand> = args
                .get("bands")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            bands.truncate(MAX_PEQ_BANDS);
            let cfg = DspConfig {
                preamp_db: args.get("preamp_db").and_then(Value::as_f64).unwrap_or(0.0),
                bands,
                crossfeed_enabled: args.get("crossfeed_enabled").and_then(Value::as_bool).unwrap_or(false),
                dither_24bit: true,
                preset_name: args.get("preset_name").and_then(Value::as_str).unwrap_or("AI Calibrated PEQ").chars().take(80).collect(),
                headspace: args.get("headspace").and_then(|v| serde_json::from_value::<orbis_types::HeadSpaceConfig>(v.clone()).ok()).unwrap_or_default().sanitized(),
                dither: args.get("dither").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
                ..Default::default()
            };
            core.send(guard_ai_command(OrbisCommand::ApplyDsp { config: cfg })).await
        }
        "switch_edition" => {
            let ck = args.get("cluster_key").and_then(Value::as_str).unwrap_or("").to_string();
            let ed = args.get("edition_label").and_then(Value::as_str).unwrap_or("").to_string();
            core.send(OrbisCommand::SwitchEdition { cluster_key: ck, edition_label: ed }).await
        }
        "stage_tag_edit" => {
            let mut patches: Vec<TagPatch> = args
                .get("patches")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            patches.truncate(64);
            let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(true);
            if !dry_run {
                return OrbisResponse::Error {
                    code: "confirmation_required".into(),
                    message: "Autonomous MCP tag writes are disabled; stage_tag_edit only supports dry_run=true preview".into(),
                };
            }
            let cmd = guard_ai_command(OrbisCommand::StageTagEdits { patches, dry_run: true });
            core.send(cmd).await
        }
        "generate_ui_deck" => {
            let slug = args.get("slug").and_then(Value::as_str).unwrap_or("ai-deck").to_string();
            let layout_json = args.get("layout_json").and_then(Value::as_str).unwrap_or("{}").to_string();
            let theme_json = args.get("theme_json").and_then(Value::as_str).map(str::to_string);
            let widget_js = args.get("widget_js").and_then(Value::as_str).map(str::to_string);
            generate_ui_deck(core, slug, layout_json, theme_json, widget_js).await
        }
        "run_ui_command" => run_ui_command(&args).await,
        _ => OrbisResponse::Error { code: "unknown_tool".into(), message: format!("unknown MCP tool: {name}") },
    }
}
