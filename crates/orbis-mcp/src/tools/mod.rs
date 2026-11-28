use crate::deck_tool::{generate_ui_deck, run_ui_command};
use crate::sonic_assistant::guard_ai_command;
use orbis_control::CoreHandle;
use orbis_types::{
    DspConfig, LensCriteria, OrbisCommand, OrbisResponse, PeqBand, PlaybackPolicy, TagPatch,
};
use serde_json::Value;

mod schemas;
pub use schemas::tool_schemas;

pub async fn dispatch_tool(core: &CoreHandle, name: &str, args: Value) -> OrbisResponse {
    match name {
        "search_library" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(25)
                .min(100) as usize;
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
            let interrupt = args
                .get("interrupt_current")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let policy = if interrupt {
                PlaybackPolicy::InterruptCurrent
            } else {
                PlaybackPolicy::EnqueueNext
            };
            let cmd = match action {
                "play" => OrbisCommand::Play,
                "pause" => OrbisCommand::Pause,
                "toggle" => OrbisCommand::TogglePlay,
                "next" => OrbisCommand::Next,
                "prev" => OrbisCommand::Prev,
                "seek" => OrbisCommand::Seek {
                    seconds: args.get("seconds").and_then(Value::as_f64).unwrap_or(0.0),
                },
                "volume" => OrbisCommand::SetVolume {
                    volume: args
                        .get("volume")
                        .and_then(Value::as_u64)
                        .unwrap_or(50)
                        .min(100) as u8,
                },
                "play_track" => OrbisCommand::PlayTrack {
                    track_id: args
                        .get("track_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    policy,
                },
                _ => {
                    return OrbisResponse::Error {
                        code: "bad_action".into(),
                        message: format!("unknown action: {action}"),
                    };
                }
            };
            core.send(cmd).await
        }
        "start_orbit_radio" => {
            let seed = args
                .get("seed_track_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(15)
                .min(25) as usize;
            let interrupt = args
                .get("interrupt_current")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let policy = if interrupt {
                PlaybackPolicy::InterruptCurrent
            } else {
                PlaybackPolicy::EnqueueNext
            };
            core.send(OrbisCommand::StartOrbitRadio {
                seed_track_id: seed,
                limit,
                policy,
            })
            .await
        }
        "configure_dsp_peq" => {
            if let Some(pid) = args.get("profile_id").and_then(Value::as_str) {
                return core
                    .send(OrbisCommand::ApplyGearProfile {
                        profile_id: pid.to_string(),
                    })
                    .await;
            }
            let bands: Vec<PeqBand> = args
                .get("bands")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let cfg = DspConfig {
                preamp_db: args.get("preamp_db").and_then(Value::as_f64).unwrap_or(0.0),
                bands,
                crossfeed_enabled: args
                    .get("crossfeed_enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                dither_24bit: true,
                loudness_norm: Default::default(),
                preset_name: args
                    .get("preset_name")
                    .and_then(Value::as_str)
                    .unwrap_or("AI Calibrated PEQ")
                    .to_string(),
            };
            core.send(OrbisCommand::ApplyDsp { config: cfg }).await
        }
        "switch_edition" => {
            let ck = args
                .get("cluster_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let ed = args
                .get("edition_label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            core.send(OrbisCommand::SwitchEdition {
                cluster_key: ck,
                edition_label: ed,
            })
            .await
        }
        "stage_tag_edit" => {
            let patches: Vec<TagPatch> = args
                .get("patches")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(true);
            let cmd = if dry_run {
                guard_ai_command(OrbisCommand::StageTagEdits {
                    patches,
                    dry_run: true,
                })
            } else {
                OrbisCommand::StageTagEdits {
                    patches,
                    dry_run: false,
                }
            };
            core.send(cmd).await
        }
        "generate_ui_deck" => {
            let slug = args
                .get("slug")
                .and_then(Value::as_str)
                .unwrap_or("ai-deck")
                .to_string();
            let layout_json = args
                .get("layout_json")
                .and_then(Value::as_str)
                .unwrap_or("{}")
                .to_string();
            let theme_json = args
                .get("theme_json")
                .and_then(Value::as_str)
                .map(str::to_string);
            let widget_js = args
                .get("widget_js")
                .and_then(Value::as_str)
                .map(str::to_string);
            generate_ui_deck(core, slug, layout_json, theme_json, widget_js).await
        }
        "run_ui_command" => run_ui_command(&args).await,
        _ => OrbisResponse::Error {
            code: "unknown_tool".into(),
            message: format!("unknown MCP tool: {name}"),
        },
    }
}
