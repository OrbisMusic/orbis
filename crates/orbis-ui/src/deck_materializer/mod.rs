use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{
    render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rgba, Styled, div, rgb,
};
use orbis_deck::{DeckSandbox, DeckTheme, ShaderMode, SlotKind};
use orbis_types::MeterTapSnapshot;

mod submenu;
mod virtual_node;

pub use submenu::render_deck_submenu;
pub use virtual_node::materialize_virtual_node;

/// Applies a hot-swappable `DeckTheme` pack on top of the active GPUI palette (for non-default decks).
pub fn apply_deck_theme(
    base: Palette,
    deck_id: &str,
    theme: &DeckTheme,
    is_light: bool,
) -> Palette {
    if deck_id == "studio-reference" || is_light {
        return base;
    }
    let (accent, surface) = (rgb(theme.accent_hex), rgb(theme.surface_hex));
    let mut out = base;
    out.accent = accent;
    out.primary_btn = accent;
    out.canvas = rgb(theme.canvas_hex);
    out.surface = surface;
    out.card = surface;
    out.modal = surface;
    out.rail = surface;
    out.rail_glass = Rgba {
        a: theme.vibrancy_opacity.clamp(0.45, 0.96),
        ..surface
    };
    out.active_glass = Rgba { a: 0.20, ..accent };
    out.badge_bg = Rgba { a: 0.16, ..accent };
    out.ink = rgb(theme.text_hex);
    out.muted = rgb(theme.muted_hex);
    out
}

/// Renders active Chameleon `Orbis Deck` visual slots (`VuRack`, `Spectrum`, `JsWidget`) natively in GPUI.
pub fn render_deck_stage_widgets(
    app: &OrbisApp,
    snap: &MeterTapSnapshot,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let bundle = &app.engine_ui.deck_bundle;
    let mut visible_slots = Vec::new();
    bundle.layout.root.collect_visible_slots(&mut visible_slots);
    let mut out = Vec::new();
    for (idx, slot) in visible_slots.iter().enumerate() {
        match slot {
            SlotKind::VuRack => {
                let card = match bundle.theme.shader_mode {
                    ShaderMode::RetroLcd => render_retro_lcd_strip(app, snap, p),
                    _ => render_analog_vu_card(&bundle.theme.name, snap, p),
                };
                out.push(
                    div()
                        .id(("deck-slot-vu", idx))
                        .mb(p.px(14.0))
                        .child(card)
                        .into_any_element(),
                );
            }
            SlotKind::Spectrum => {
                let sp = render_spectrum_canvas(snap.clone(), 48, p);
                out.push(
                    div()
                        .id(("deck-slot-spec", idx))
                        .mb(p.px(14.0))
                        .child(sp)
                        .into_any_element(),
                );
            }
            SlotKind::JsWidget(_) => {
                if let Some(ref js) = bundle.widget_js {
                    out.push(render_sandboxed_widget(app, js, snap, p, cx));
                }
            }
            _ => {}
        }
    }
    if let Some(ref js) = bundle.widget_js
        && !visible_slots
            .iter()
            .any(|s| matches!(s, SlotKind::JsWidget(_)))
    {
        out.push(render_sandboxed_widget(app, js, snap, p, cx));
    }
    out
}

pub(crate) fn render_sandboxed_widget(
    app: &OrbisApp,
    script: &str,
    snap: &MeterTapSnapshot,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let title = app
        .current_track()
        .map(|t| t.title.as_str())
        .unwrap_or("Orbis Ready");
    let artist = app.current_track().map(|t| t.artist.as_str()).unwrap_or("");
    let state_json = serde_json::json!({
        "playing": app.is_playing(),
        "trackTitle": title,
        "artist": artist,
        "volume": app.session.volume,
        "peakL": snap.peak_linear[0],
        "peakR": snap.peak_linear[1],
        "activeDeck": app.active_deck_id,
    })
    .to_string();
    let evaluated = DeckSandbox::default().render_widget(script, &state_json);
    let r = app
        .engine_ui
        .deck_bundle
        .theme
        .corner_radius_px
        .clamp(0.0, 24.0);
    div()
        .mb(p.px(14.0))
        .p(p.px(12.0))
        .rounded(p.r(r))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .child(materialize_virtual_node(&evaluated.node, "w", snap, p, cx))
        .into_any_element()
}
