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
            "description": "Run multi-dimensional Facet Lens filters (+genres, -formats, min_lra, min_sample_rate) and return counts + matching track IDs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_genres": { "type": "array", "items": { "type": "string" } },
                    "exclude_formats": { "type": "array", "items": { "type": "string" } },
                    "min_lra": { "type": "number" },
                    "min_sample_rate": { "type": "integer" },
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
                    "bands": { "type": "array", "items": { "type": "object" } }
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
                "properties": {
                    "command": { "type": "string" },
                    "args": { "type": "object" }
                },
                "required": ["command"]
            }
        }),
    ]
}
