use crate::config_home::valid_slug;
use serde_json::{Map, Value};

/// Metadata entry describing a built-in UI/control command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandDescriptor {
    pub name: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    pub args_schema: &'static str,
}

const fn cmd(
    name: &'static str,
    group: &'static str,
    description: &'static str,
    args_schema: &'static str,
) -> CommandDescriptor {
    CommandDescriptor { name, group, description, args_schema }
}

/// Authoritative catalog of UI, playback, queue, DSP, theme, layout, mod, and app commands.
pub const COMMAND_CATALOG: &[CommandDescriptor] = &[
    cmd("playback.play", "playback", "Start or resume playback", "{}"),
    cmd("playback.pause", "playback", "Pause active playback", "{}"),
    cmd("playback.toggle", "playback", "Toggle play/pause state", "{}"),
    cmd("playback.next", "playback", "Advance to the next track in queue", "{}"),
    cmd("playback.prev", "playback", "Return to the previous track", "{}"),
    cmd("playback.seek", "playback", "Seek playback position or relative delta", "{ seconds?: number >= 0, delta?: number }"),
    cmd("playback.volume", "playback", "Set output volume percentage", "{ volume: number (0..=100) }"),
    cmd("playback.mute", "playback", "Set or toggle output mute", "{ muted?: boolean }"),
    cmd("queue.play_track", "queue", "Play a track immediately by ID", "{ track_id: string }"),
    cmd("queue.enqueue", "queue", "Add a track to the queue", "{ track_id: string, position?: \"next\" | \"last\" }"),
    cmd("queue.orbit_radio", "queue", "Seed or start Orbit Radio", "{ seed_track_id?: string, limit?: integer (1..=100) }"),
    cmd("dsp.apply_profile", "dsp", "Apply a named DSP/gear profile", "{ profile_id: string }"),
    cmd("dsp.toggle_crossfeed", "dsp", "Set or toggle headphone crossfeed", "{ enabled?: boolean }"),
    cmd("theme.switch", "theme", "Switch the active theme by slug", "{ id: slug }"),
    cmd("theme.clone", "theme", "Clone a theme into a new user slug", "{ slug: slug, id?: slug }"),
    cmd("theme.reset", "theme", "Restore the default studio-reference theme", "{}"),
    cmd("layout.toggle", "layout", "Toggle visibility of a layout node", "{ node_id: string }"),
    cmd("layout.show", "layout", "Show a layout node", "{ node_id: string }"),
    cmd("layout.hide", "layout", "Hide a layout node", "{ node_id: string }"),
    cmd("layout.resize", "layout", "Resize a split or dock layout node", "{ node_id: string, size: number > 0 }"),
    cmd("layout.select", "layout", "Select active child in a stack node", "{ stack_id: string, active: string | integer >= 0 }"),
    cmd("layout.clone", "layout", "Clone a layout into a new user slug", "{ slug: slug, id?: slug }"),
    cmd("layout.reset", "layout", "Reset active layout click state to defaults", "{}"),
    cmd("mod.enable", "mod", "Enable a mod in settings", "{ name: slug }"),
    cmd("mod.disable", "mod", "Disable a mod in settings", "{ name: slug }"),
    cmd("mod.open", "mod", "Open a mod overlay or focus a mounted mod", "{ name: slug, props?: object }"),
    cmd("mod.clone", "mod", "Clone a mod into a new user slug", "{ name: slug, slug: slug }"),
    cmd("mod.reload", "mod", "Reload one mod or all active mods", "{ name?: slug }"),
    cmd("overlay.close", "overlay", "Close an active overlay or topmost overlay", "{ id?: string }"),
    cmd("window.reload", "window", "Reload workspace themes, layouts, and mods", "{}"),
    cmd("app.settings", "app", "Open or toggle the Settings view", "{ tab?: string }"),
    cmd("app.palette", "app", "Open the Cmd+K command palette", "{ query?: string }"),
    cmd("app.reset", "app", "Safe-reset broken workspace configs to studio-reference", "{}"),
    cmd("app.zoom_in", "app", "Increase UI zoom factor", "{ step?: number > 0 }"),
    cmd("app.zoom_out", "app", "Decrease UI zoom factor", "{ step?: number > 0 }"),
    cmd("app.zoom_reset", "app", "Reset UI zoom factor to 1.0", "{}"),
];

/// Looks up a command descriptor by exact name.
pub fn find_command(name: &str) -> Option<&'static CommandDescriptor> {
    COMMAND_CATALOG.iter().find(|entry| entry.name == name)
}

/// Validates that `name` exists in [`COMMAND_CATALOG`] and `args` matches its argument schema.
///
/// # Errors
/// Returns a descriptive English validation error if the command is unknown or any argument has
/// a missing required field or invalid type/range.
pub fn validate_command_call(name: &str, args: &Value) -> Result<(), String> {
    if find_command(name).is_none() {
        return Err(format!("unknown command: {name}"));
    }
    let empty = Map::new();
    let obj = match args {
        Value::Object(map) => map,
        Value::Null => &empty,
        _ => return Err(format!("{name}: args must be a JSON object")),
    };

    match name {
        "playback.play" | "playback.pause" | "playback.toggle" | "playback.next"
        | "playback.prev" | "theme.reset" | "layout.reset" | "window.reload"
        | "app.reset" | "app.zoom_reset" => Ok(()),
        "playback.seek" => validate_seek(obj),
        "playback.volume" => {
            let v = req_num(obj, name, "volume")?;
            if !(0.0..=100.0).contains(&v) {
                return Err("playback.volume: 'volume' must be within 0..=100".into());
            }
            Ok(())
        }
        "playback.mute" => opt_bool(obj, name, "muted"),
        "queue.play_track" => req_str(obj, name, "track_id"),
        "queue.enqueue" => {
            req_str(obj, name, "track_id")?;
            if let Some(pos) = obj.get("position")
                && !matches!(pos.as_str(), Some("next" | "last"))
            {
                return Err("queue.enqueue: 'position' must be \"next\" or \"last\"".into());
            }
            Ok(())
        }
        "queue.orbit_radio" => {
            opt_non_empty_str(obj, name, "seed_track_id")?;
            if let Some(limit) = obj.get("limit") {
                let n = limit
                    .as_u64()
                    .ok_or_else(|| "queue.orbit_radio: 'limit' must be an integer".to_string())?;
                if !(1..=100).contains(&n) {
                    return Err("queue.orbit_radio: 'limit' must be within 1..=100".into());
                }
            }
            Ok(())
        }
        "dsp.apply_profile" => req_str(obj, name, "profile_id"),
        "dsp.toggle_crossfeed" => opt_bool(obj, name, "enabled"),
        "theme.switch" => req_slug(obj, name, "id"),
        "theme.clone" | "layout.clone" => {
            req_slug(obj, name, "slug")?;
            opt_slug(obj, name, "id")
        }
        "layout.toggle" | "layout.show" | "layout.hide" => req_str(obj, name, "node_id"),
        "layout.resize" => {
            req_str(obj, name, "node_id")?;
            let size = req_num(obj, name, "size")?;
            if size <= 0.0 {
                return Err("layout.resize: 'size' must be > 0".into());
            }
            Ok(())
        }
        "layout.select" => {
            req_str(obj, name, "stack_id")?;
            match obj.get("active") {
                Some(Value::String(s)) if !s.trim().is_empty() => Ok(()),
                Some(Value::Number(n)) if n.as_u64().is_some() => Ok(()),
                _ => Err("layout.select: 'active' must be a non-empty string or integer >= 0".into()),
            }
        }
        "mod.enable" | "mod.disable" => req_slug(obj, name, "name"),
        "mod.open" => {
            req_slug(obj, name, "name")?;
            if let Some(props) = obj.get("props")
                && !props.is_object()
            {
                return Err("mod.open: 'props' must be a JSON object".into());
            }
            Ok(())
        }
        "mod.clone" => {
            req_slug(obj, name, "name")?;
            req_slug(obj, name, "slug")
        }
        "mod.reload" => opt_slug(obj, name, "name"),
        "overlay.close" => opt_non_empty_str(obj, name, "id"),
        "app.settings" => opt_non_empty_str(obj, name, "tab"),
        "app.palette" => match obj.get("query") {
            None | Some(Value::String(_)) => Ok(()),
            Some(_) => Err("app.palette: 'query' must be a string".into()),
        },
        "app.zoom_in" | "app.zoom_out" => match obj.get("step") {
            None => Ok(()),
            Some(v) => match v.as_f64() {
                Some(n) if n.is_finite() && n > 0.0 => Ok(()),
                _ => Err(format!("{name}: 'step' must be a positive number")),
            },
        },
        _ => Err(format!("unknown command: {name}")),
    }
}

fn validate_seek(obj: &Map<String, Value>) -> Result<(), String> {
    let has_seconds = obj.contains_key("seconds");
    let has_delta = obj.contains_key("delta");
    if !has_seconds && !has_delta {
        return Err("playback.seek: requires numeric 'seconds' or 'delta'".into());
    }
    if has_seconds {
        let secs = req_num(obj, "playback.seek", "seconds")?;
        if secs < 0.0 {
            return Err("playback.seek: 'seconds' must be >= 0".into());
        }
    }
    if has_delta {
        req_num(obj, "playback.seek", "delta")?;
    }
    Ok(())
}

fn req_num(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<f64, String> {
    obj.get(key)
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{cmd}: '{key}' must be a finite number"))
}

fn req_str(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<(), String> {
    match obj.get(key).and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => Ok(()),
        _ => Err(format!("{cmd}: '{key}' must be a non-empty string")),
    }
}

fn opt_non_empty_str(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<(), String> {
    match obj.get(key) {
        None => Ok(()),
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(()),
        Some(_) => Err(format!("{cmd}: '{key}' must be a non-empty string")),
    }
}

fn req_slug(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<(), String> {
    match obj.get(key).and_then(Value::as_str) {
        Some(s) if valid_slug(s) => Ok(()),
        _ => Err(format!("{cmd}: '{key}' must be a valid slug")),
    }
}

fn opt_slug(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<(), String> {
    match obj.get(key) {
        None => Ok(()),
        Some(Value::String(s)) if valid_slug(s) => Ok(()),
        Some(_) => Err(format!("{cmd}: '{key}' must be a valid slug")),
    }
}

fn opt_bool(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<(), String> {
    match obj.get(key) {
        None | Some(Value::Bool(_)) => Ok(()),
        Some(_) => Err(format!("{cmd}: '{key}' must be a boolean")),
    }
}
