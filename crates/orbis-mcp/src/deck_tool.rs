use orbis_control::{CoreHandle, ui_sock_request};
use orbis_deck::{
    DeckLayout, DeckSandbox, HomePaths, OrbisHome, ThemePack, resolve_home_dir, valid_slug,
    validate_command_call, write_atomic,
};
use orbis_types::{OrbisCommand, OrbisResponse};
use serde_json::{Value, json};

/// Validates an AI-generated Chameleon Deck (layout JSON + optional QuickJS widget sandbox check)
/// and installs it safely into `decks/personal/<slug>` (never mutating shipped presets).
pub async fn apply_generated_deck_safe(
    core: &CoreHandle,
    slug: String,
    layout_json: String,
    theme_json: Option<String>,
    widget_js: Option<String>,
) -> OrbisResponse {
    if serde_json::from_str::<DeckLayout>(&layout_json).is_err() {
        return OrbisResponse::Error {
            code: "invalid_layout_json".into(),
            message: "layout_json failed DeckLayout schema validation".into(),
        };
    }
    if let Some(ref js) = widget_js {
        let preview = DeckSandbox::default().render_widget(
            js,
            r#"{"playing":true,"elapsed":42,"duration":240,"volume":75,"trackTitle":"Preview","trackArtist":"Orbis","format":"FLAC","sampleRate":96000,"integrityTier":"BitPerfect","peakL":0.4,"peakR":0.4}"#,
        );
        if preview.tripped {
            return OrbisResponse::Error {
                code: "widget_sandbox_rejected".into(),
                message: preview
                    .error
                    .unwrap_or_else(|| "QuickJS widget tripped sandbox guard".into()),
            };
        }
    }
    core.send(OrbisCommand::ApplyGeneratedDeck {
        slug,
        layout_json,
        theme_json,
        widget_js,
    })
    .await
}

/// Compatibility shim: also installs a valid `ThemePack` `theme_json` as
/// `<home>/themes/<slug>.json`. Returns the written path, or `None` for legacy/invalid themes.
pub fn install_generated_theme(
    home: &OrbisHome,
    slug: &str,
    theme_json: &str,
) -> Option<std::path::PathBuf> {
    if !valid_slug(slug) {
        return None;
    }
    let mut pack: ThemePack = serde_json::from_str(theme_json).ok()?;
    pack.id = slug.to_string();
    pack.validate(Some(slug)).ok()?;
    let path = home.paths().themes.join(format!("{slug}.json"));
    write_atomic(&path, &serde_json::to_vec_pretty(&pack).ok()?).ok()?;
    Some(path)
}

/// `generate_ui_deck`: legacy deck install, then (best effort) theme install + `ui.sock` switch.
pub async fn generate_ui_deck(
    core: &CoreHandle,
    slug: String,
    layout_json: String,
    theme_json: Option<String>,
    widget_js: Option<String>,
) -> OrbisResponse {
    let theme = theme_json.clone();
    let resp =
        apply_generated_deck_safe(core, slug.clone(), layout_json, theme_json, widget_js).await;
    if matches!(resp, OrbisResponse::Error { .. }) {
        return resp;
    }
    if let Some(theme) = theme {
        let _ = tokio::task::spawn_blocking(move || {
            let home = OrbisHome::open(resolve_home_dir()).ok()?;
            install_generated_theme(&home, &slug, &theme)?;
            ui_sock_request(
                &home.paths().ui_sock,
                "theme.switch",
                &json!({ "id": slug }),
            )
            .ok()
        })
        .await;
    }
    resp
}

/// Commands an MCP agent may not trigger: `app.reset` moves user files aside.
const MCP_DENIED_UI_COMMANDS: &[&str] = &["app.reset"];

/// `run_ui_command`: validated catalog call (or read-only `status`) on the live GUI's `ui.sock`.
pub async fn run_ui_command(args: &Value) -> OrbisResponse {
    let err = |code: &str, message: String| OrbisResponse::Error {
        code: code.into(),
        message,
    };
    let cmd = args
        .get("command")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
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
        Ok(Ok(v)) if v["ok"] == true => OrbisResponse::Ok {
            message: v["result"].to_string(),
        },
        Ok(Ok(v)) => err(
            "ui_command_failed",
            v["error"].as_str().unwrap_or("").into(),
        ),
        _ => err(
            "no_gui",
            "no Orbis window is running (ui.sock unreachable)".into(),
        ),
    }
}
