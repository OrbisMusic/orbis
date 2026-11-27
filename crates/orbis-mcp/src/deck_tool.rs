use orbis_control::CoreHandle;
use orbis_deck::{DeckLayout, DeckSandbox, DeckTheme};
use orbis_types::{OrbisCommand, OrbisResponse};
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
        return OrbisResponse::Error {
            code: "invalid_slug".into(),
            message: "Deck slug must be 1..=64 characters".into(),
        };
    }
    if layout_json.len() > MAX_LAYOUT_BYTES {
        return OrbisResponse::Error {
            code: "layout_too_large".into(),
            message: "layout_json exceeded 64 KiB limit".into(),
        };
    }
    if serde_json::from_str::<DeckLayout>(&layout_json).is_err() {
        return OrbisResponse::Error {
            code: "invalid_layout_json".into(),
            message: "layout_json failed DeckLayout schema validation".into(),
        };
    }
    let clean_theme = match theme_json {
        Some(raw) => {
            if raw.len() > MAX_THEME_BYTES {
                return OrbisResponse::Error {
                    code: "theme_too_large".into(),
                    message: "theme_json exceeded 32 KiB limit".into(),
                };
            }
            let Ok(mut theme) = serde_json::from_str::<DeckTheme>(&raw) else {
                return OrbisResponse::Error {
                    code: "invalid_theme_json".into(),
                    message: "theme_json failed DeckTheme schema validation".into(),
                };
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
            return OrbisResponse::Error {
                code: "widget_too_large".into(),
                message: "widget_js exceeded 64 KiB limit".into(),
            };
        }
        let js_owned = js.clone();
        let preview = tokio::task::spawn_blocking(move || {
            DeckSandbox::default().render_widget(
                &js_owned,
                r#"{"playing":true,"elapsed":42,"duration":240,"volume":75,"trackTitle":"Preview","trackArtist":"Orbis","format":"FLAC","sampleRate":96000,"integrityTier":"BitPerfect","peakL":0.4,"peakR":0.4}"#,
            )
        })
        .await;
        match preview {
            Ok(p) if !p.tripped => {}
            Ok(p) => {
                return OrbisResponse::Error {
                    code: "widget_sandbox_rejected".into(),
                    message: p.error.unwrap_or_else(|| "QuickJS widget tripped sandbox guard".into()),
                };
            }
            Err(e) => {
                return OrbisResponse::Error {
                    code: "widget_sandbox_rejected".into(),
                    message: format!("QuickJS sandbox task failed: {e}"),
                };
            }
        }
    }
    core.send(OrbisCommand::ApplyGeneratedDeck { slug, layout_json, theme_json: clean_theme, widget_js }).await
}
