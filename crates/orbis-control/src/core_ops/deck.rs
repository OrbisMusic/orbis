use crate::core_bus::OrbisCore;
use orbis_deck::{DeckLayout, DeckSandbox, DeckTheme};
use orbis_types::{CoreEvent, OrbisResponse};

impl OrbisCore {
    pub(crate) fn handle_generated_deck(
        &mut self,
        slug: String,
        layout_json: String,
        theme_json: Option<String>,
        widget_js: Option<String>,
    ) -> OrbisResponse {
        if let Some(ref js) = widget_js {
            let check = DeckSandbox::default().render_widget(
                js,
                r#"{"playing":false,"trackTitle":"Preview","peakL":0.1,"peakR":0.1}"#,
            );
            if check.tripped {
                return OrbisResponse::Error {
                    code: "sandbox_rejected".into(),
                    message: check
                        .error
                        .unwrap_or_else(|| "widget failed sandbox".into()),
                };
            }
        }
        let layout = match serde_json::from_str::<DeckLayout>(&layout_json) {
            Ok(l) => l,
            Err(e) => {
                return OrbisResponse::Error {
                    code: "invalid_layout".into(),
                    message: format!("invalid deck layout JSON: {e}"),
                };
            }
        };
        let theme = match theme_json.as_deref() {
            Some(raw) => match serde_json::from_str::<DeckTheme>(raw) {
                Ok(t) => t,
                Err(e) => {
                    return OrbisResponse::Error {
                        code: "invalid_theme".into(),
                        message: format!("invalid deck theme JSON: {e}"),
                    };
                }
            },
            None => DeckTheme::default(),
        };
        match self
            .decks
            .save_personal(&slug, layout, theme, widget_js.as_deref())
        {
            Ok(id) => {
                self.active_deck = id.clone();
                self.emit(CoreEvent::DeckChanged {
                    deck_id: id.clone(),
                });
                OrbisResponse::Ok {
                    message: format!("activated deck {id}"),
                }
            }
            Err(e) => OrbisResponse::Error {
                code: "deck_save_error".into(),
                message: e.to_string(),
            },
        }
    }
}
