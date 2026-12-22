pub use crate::commands_catalog::{COMMAND_CATALOG, CommandDescriptor, find_command};
use crate::config_home::valid_slug;
use serde_json::{Map, Value};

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
        "playback.play" | "playback.pause" | "playback.toggle" | "playback.next" | "playback.prev" | "theme.reset" | "layout.reset" | "window.reload"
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
                let n = limit.as_u64().ok_or_else(|| "queue.orbit_radio: 'limit' must be an integer".to_string())?;
                if !(1..=100).contains(&n) {
                    return Err("queue.orbit_radio: 'limit' must be within 1..=100".into());
                }
            }
            Ok(())
        }
        "widgets.edit" => Ok(()),
        "widgets.add" => req_slug(obj, name, "kind"),
        "widgets.remove" => req_str(obj, name, "id"),
        "widgets.skin" => match obj.get("skin").and_then(Value::as_str) {
            Some("glass" | "analog" | "neon" | "default") => Ok(()),
            _ => Err("widgets.skin: 'skin' must be glass, analog, neon or default".into()),
        },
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
        "queue.shuffle" | "queue.repeat" | "playback.stop" | "dsp.toggle_eq" | "theme.next" | "theme.back" | "window.pin" | "window.minimize"
        | "window.close" | "app.add_folder" => Ok(()),
        "window.resize" => {
            let w = req_num(obj, name, "width")?;
            if !(240.0..=8192.0).contains(&w) {
                return Err("window.resize: 'width' must be within 240..=8192".into());
            }
            Ok(())
        }
        "dsp.set_band" | "dsp.set_preamp" => {
            if name == "dsp.set_band" && req_num(obj, name, "index")? < 0.0 {
                return Err("dsp.set_band: 'index' must be >= 0".into());
            }
            req_num(obj, name, "gain_db").map(|_| ())
        }
        _ => Err(format!("unknown command: {name}")),
    }
}

fn validate_seek(obj: &Map<String, Value>) -> Result<(), String> {
    let has_seconds = obj.contains_key("seconds");
    let has_delta = obj.contains_key("delta");
    if !has_seconds && !has_delta {
        return Err("playback.seek: requires numeric 'seconds' or 'delta'".into());
    }
    if has_seconds && req_num(obj, "playback.seek", "seconds")? < 0.0 {
        return Err("playback.seek: 'seconds' must be >= 0".into());
    }
    if has_delta {
        req_num(obj, "playback.seek", "delta")?;
    }
    Ok(())
}

fn req_num(obj: &Map<String, Value>, cmd: &str, key: &str) -> Result<f64, String> {
    obj.get(key).and_then(Value::as_f64).filter(|n| n.is_finite()).ok_or_else(|| format!("{cmd}: '{key}' must be a finite number"))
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
