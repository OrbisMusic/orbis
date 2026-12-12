use orbis_control::{CoreHandle, ui_sock_request};
use orbis_deck::{
    DeckLayout, DeckSandbox, DeckTheme, HomePaths, OrbisHome, PREVIEW_STATE_JSON, ThemePack, resolve_home_dir, valid_slug, validate_command_call, write_atomic,
};
use orbis_types::{OrbisCommand, OrbisResponse};
use serde_json::{Value, json};
use std::path::{Component, Path};

const MAX_LAYOUT_BYTES: usize = 64 * 1024;
const MAX_THEME_BYTES: usize = 32 * 1024;
const MAX_WIDGET_BYTES: usize = 64 * 1024;

fn is_safe_relative_font(raw: &str) -> bool {
    let p = Path::new(raw);
    if p.is_absolute() || raw.is_empty() || raw.len() > 256 {
        return false;
    }
    p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Validates an AI-generated Chameleon Deck (layout JSON + theme + optional QuickJS widget sandbox check)
/// and installs it safely into `decks/personal/<slug>` (never mutating shipped presets).
pub async fn apply_generated_deck_safe(
    core: &CoreHandle,
    slug: String,
    layout_json: String,
    theme_json: Option<String>,
    widget_js: Option<String>,
) -> OrbisResponse {
    if slug.trim().is_empty() || slug.len() > 64 {
        return OrbisResponse::Error { code: "invalid_slug".into(), message: "Deck slug must be 1..=64 characters".into() };
    }
    if layout_json.len() > MAX_LAYOUT_BYTES {
        return OrbisResponse::Error { code: "layout_too_large".into(), message: "layout_json exceeded 64 KiB limit".into() };
    }
    if serde_json::from_str::<DeckLayout>(&layout_json).is_err() {
        return OrbisResponse::Error { code: "invalid_layout_json".into(), message: "layout_json failed DeckLayout schema validation".into() };
    }
    let clean_theme = match theme_json {
        Some(raw) => {
            if raw.len() > MAX_THEME_BYTES {
                return OrbisResponse::Error { code: "theme_too_large".into(), message: "theme_json exceeded 32 KiB limit".into() };
            }
            let Ok(mut theme) = serde_json::from_str::<DeckTheme>(&raw) else {
                return OrbisResponse::Error { code: "invalid_theme_json".into(), message: "theme_json failed DeckTheme schema validation".into() };
            };
            if let Some(ref fp) = theme.custom_font_path
                && !is_safe_relative_font(fp)
            {
                return OrbisResponse::Error {
                    code: "invalid_font_path".into(),
                    message: "custom_font_path must be a relative path inside the deck directory".into(),
                };
            }
            theme.normalize();
            serde_json::to_string_pretty(&theme).ok()
        }
        None => None,
    };
    if let Some(ref js) = widget_js {
        if js.len() > MAX_WIDGET_BYTES {
            return OrbisResponse::Error { code: "widget_too_large".into(), message: "widget_js exceeded 64 KiB limit".into() };
        }
        let js_owned = js.clone();
        let preview = tokio::task::spawn_blocking(move || DeckSandbox::default().render_widget(&js_owned, PREVIEW_STATE_JSON)).await;
        match preview {
            Ok(p) if !p.tripped => {}
            Ok(p) => {
                return OrbisResponse::Error {
                    code: "widget_sandbox_rejected".into(),
                    message: p.error.unwrap_or_else(|| "QuickJS widget tripped sandbox guard".into()),
                };
            }
            Err(e) => {
                return OrbisResponse::Error { code: "widget_sandbox_rejected".into(), message: format!("QuickJS sandbox task failed: {e}") };
            }
        }
    }
    core.send(OrbisCommand::ApplyGeneratedDeck { slug, layout_json, theme_json: clean_theme, widget_js }).await
}

/// Compatibility shim: also installs a valid `ThemePack` `theme_json` as
/// `<home>/themes/<slug>.json`. Returns the written path, or `None` for legacy/invalid themes (a taken slug gets a `-N` suffix).
pub fn install_generated_theme(home: &OrbisHome, slug: &str, theme_json: &str) -> Option<std::path::PathBuf> {
    if !valid_slug(slug) {
        return None;
    }
    let mut pack: ThemePack = serde_json::from_str(theme_json).ok()?;
    // Never over a theme the user has (the agent picks the slug): a taken one gets `-2`, `-3`, ... like decks.
    let dir = &home.paths().themes;
    let id = std::iter::once(slug.to_string()).chain((2..1000).map(|n| format!("{slug}-{n}"))).find(|id| !dir.join(format!("{id}.json")).exists())?;
    pack.id.clone_from(&id);
    pack.validate(Some(&id)).ok()?;
    let path = dir.join(format!("{id}.json"));
    write_atomic(&path, &serde_json::to_vec_pretty(&pack).ok()?).ok()?;
    Some(path)
}

/// `generate_ui_deck`: legacy deck install, then (best effort) theme install + `ui.sock` switch.
pub async fn generate_ui_deck(core: &CoreHandle, slug: String, layout_json: String, theme_json: Option<String>, widget_js: Option<String>) -> OrbisResponse {
    let theme = theme_json.clone();
    let resp = apply_generated_deck_safe(core, slug.clone(), layout_json, theme_json, widget_js).await;
    if matches!(resp, OrbisResponse::Error { .. }) {
        return resp;
    }
    if let Some(theme) = theme {
        let _ = tokio::task::spawn_blocking(move || {
            let home = OrbisHome::open(resolve_home_dir()).ok()?;
            let path = install_generated_theme(&home, &slug, &theme)?;
            let id = path.file_stem()?.to_str()?;
            ui_sock_request(&home.paths().ui_sock, "theme.switch", &json!({ "id": id })).ok()
        })
        .await;
    }
    resp
}

/// Commands an MCP agent may not trigger: reset/reload/volume/unrestricted playback & mod switches.
const MCP_DENIED_UI_COMMANDS: &[&str] =
    &["app.reset", "playback.volume", "playback.mute", "queue.play_track", "mod.enable", "mod.disable", "mod.clone", "window.reload"];

/// `run_ui_command`: validated catalog call (or read-only `status`) on the live GUI's `ui.sock`.
pub async fn run_ui_command(args: &Value) -> OrbisResponse {
    let err = |code: &str, message: String| OrbisResponse::Error { code: code.into(), message };
    let cmd = args.get("command").and_then(Value::as_str).unwrap_or("").to_string();
    let call_args = args.get("args").cloned().unwrap_or_else(|| json!({}));
    if MCP_DENIED_UI_COMMANDS.contains(&cmd.as_str()) {
        return err("denied", format!("{cmd} is not available to MCP agents"));
    }
    if cmd != "status"
        && let Err(e) = validate_command_call(&cmd, &call_args)
    {
        return err("invalid_command", e);
    }
    let sock = HomePaths::from_root(resolve_home_dir()).ui_sock;
    let reply = tokio::task::spawn_blocking(move || ui_sock_request(&sock, &cmd, &call_args)).await;
    match reply {
        Ok(Ok(v)) if v["ok"] == true => OrbisResponse::Ok { message: v["result"].to_string() },
        Ok(Ok(v)) => err("ui_command_failed", v["error"].as_str().unwrap_or("").into()),
        _ => err("no_gui", "no Orbis window is running (ui.sock unreachable)".into()),
    }
}
