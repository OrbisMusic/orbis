use orbis_control::CoreHandle;
use orbis_deck::{DeckLayout, DeckSandbox};
use orbis_types::{OrbisCommand, OrbisResponse};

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
