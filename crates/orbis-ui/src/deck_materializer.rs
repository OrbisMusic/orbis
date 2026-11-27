use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgb,
};
use orbis_deck::{DeckSandbox, DeckTheme, ShaderMode, SlotKind, VirtualNode};
use orbis_types::MeterTapSnapshot;

/// Applies a hot-swappable `DeckTheme` pack on top of the active GPUI palette (for non-default decks).
pub fn apply_deck_theme(base: Palette, deck_id: &str, theme: &DeckTheme, is_light: bool) -> Palette {
    if deck_id == "studio-reference" || is_light {
        return base;
    }
    let accent = rgb(theme.accent_hex);
    let canvas = rgb(theme.canvas_hex);
    let surface = rgb(theme.surface_hex);
    let ink = rgb(theme.text_hex);
    let muted = rgb(theme.muted_hex);
    let mut out = base;
    out.accent = accent;
    out.primary_btn = accent;
    out.canvas = canvas;
    out.card = surface;
    out.modal = surface;
    out.rail = surface;
    out.rail_glass = Rgba { a: theme.vibrancy_opacity.clamp(0.45, 0.96), ..surface };
    out.active_glass = Rgba { a: 0.20, ..accent };
    out.badge_bg = Rgba { a: 0.16, ..accent };
    out.ink = ink;
    out.muted = muted;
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
                out.push(div().id(("deck-slot-vu", idx)).mb(px(14.0)).child(card).into_any_element());
            }
            SlotKind::Spectrum => {
                out.push(
                    div()
                        .id(("deck-slot-spec", idx))
                        .mb(px(14.0))
                        .child(render_spectrum_canvas(snap.clone(), 48, p))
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
        && !visible_slots.iter().any(|s| matches!(s, SlotKind::JsWidget(_)))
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
    let title = app.current_track().map(|t| t.title.as_str()).unwrap_or("Orbis Ready");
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
    div()
        .mb(px(14.0))
        .p(px(12.0))
        .rounded(px(app.engine_ui.deck_bundle.theme.corner_radius_px.clamp(4.0, 24.0)))
        .bg(p.card)
        .border_1()
        .border_color(p.edge)
        .child(materialize_virtual_node(&evaluated.node, "w", snap, p, cx))
        .into_any_element()
}

/// Materializes a QuickJS `VirtualNode` tree directly into 100% native 120Hz GPUI elements (zero WebView).
pub fn materialize_virtual_node(
    node: &VirtualNode,
    path: &str,
    snap: &MeterTapSnapshot,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    match node {
        VirtualNode::Flex { direction, gap, children } => {
            let is_row = direction.eq_ignore_ascii_case("row");
            let mut el = div().flex().gap(px(gap.clamp(0.0, 48.0)));
            el = if is_row { el.flex_row().items_center() } else { el.flex_col() };
            for (i, child) in children.iter().enumerate() {
                el = el.child(materialize_virtual_node(child, &format!("{path}-{i}"), snap, p, cx));
            }
            el.into_any_element()
        }
        VirtualNode::Text { value, size, accent } => div()
            .text_size(px(size.clamp(9.0, 36.0)))
            .text_color(if *accent { p.accent } else { p.ink })
            .child(value.clone())
            .into_any_element(),
        VirtualNode::VirtualList { items, row_height } => {
            let h = row_height.clamp(20.0, 64.0);
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(items.iter().take(24).map(|item| {
                    div().h(px(h)).px(px(8.0)).rounded(px(6.0)).bg(p.canvas).flex().items_center().text_size(px(12.5)).text_color(p.ink).child(item.clone())
                }))
                .into_any_element()
        }
        VirtualNode::Slider { label, value, min, max, command } => {
            let span = (max - min).abs().max(1e-3);
            let frac = ((value - min) / span).clamp(0.0, 1.0);
            let cmd = command.clone();
            div()
                .id(SharedString::from(format!("deck-sl-{path}")))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .child(div().text_size(px(12.0)).text_color(p.subtle).child(label.clone()))
                .child(div().flex_1().h(px(6.0)).rounded(px(999.0)).bg(p.canvas).child(div().h_full().w(gpui::relative(frac)).rounded(px(999.0)).bg(p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| { this.run_slash_or_action(&cmd, cx); cx.notify(); }))
                .into_any_element()
        }
        VirtualNode::RotaryKnob { label, value, unit, command } => {
            let cmd = command.clone();
            div()
                .id(SharedString::from(format!("deck-knob-{path}")))
                .px(px(12.0)).py(px(8.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.edge)
                .flex().flex_col().items_center().gap(px(3.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                .child(div().text_size(px(10.5)).text_color(p.muted).child(label.clone()))
                .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!("{value:.1}{unit}")))
                .on_click(cx.listener(move |this, _, _, cx| { this.run_slash_or_action(&cmd, cx); cx.notify(); }))
                .into_any_element()
        }
        VirtualNode::VuMeter { label } => render_analog_vu_card(if label.is_empty() { "VU METER" } else { label }, snap, p),
        VirtualNode::SpectrumBar { bins } => render_spectrum_canvas(snap.clone(), usize::from(*bins), p),
        VirtualNode::ActionButton { label, command } => {
            let cmd = command.clone();
            div()
                .id(SharedString::from(format!("deck-btn-{path}")))
                .h(px(30.0)).px(px(13.0)).rounded(px(999.0)).bg(p.active_bg).border_1().border_color(p.accent)
                .flex().items_center().justify_center().cursor_pointer()
                .text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                .child(label.clone())
                .on_click(cx.listener(move |this, _, _, cx| { this.run_slash_or_action(&cmd, cx); cx.notify(); }))
                .into_any_element()
        }
        VirtualNode::ErrorCard { title, detail } => div()
            .p(px(10.0)).rounded(px(8.0)).bg(p.canvas).border_1().border_color(rgb(0xf87171))
            .flex().flex_col().gap(px(4.0))
            .child(div().text_size(px(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf87171)).child(title.clone()))
            .child(div().text_size(px(11.4)).text_color(p.muted).child(detail.clone()))
            .into_any_element(),
    }
}

impl OrbisApp {
    pub fn clone_active_deck_personal(&mut self) {
        let Some(ref store) = self.engine_ui.deck_store else { return };
        let base_slug = format!("{}-custom", self.active_deck_id.trim_start_matches("personal/"));
        let layout = self.engine_ui.deck_bundle.layout.clone_personal(&base_slug);
        let theme = self.engine_ui.deck_bundle.theme.clone();
        let js = self.engine_ui.deck_bundle.widget_js.as_deref();
        match store.save_personal(&base_slug, layout, theme, js) {
            Ok(id) => self.switch_deck(&id),
            Err(e) => {
                let err = e.to_string();
                self.toast_error(tf(self.session.locale, "toast.deck_clone_failed", &[("err", &err)]));
            }
        }
    }
}

pub fn render_deck_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let ids = app
        .engine_ui
        .deck_store
        .as_ref()
        .map(|s| s.list_ids())
        .unwrap_or_else(|| vec!["studio-reference".into(), "analog-vu-rack".into(), "compact-bar".into(), "retro-rack".into()]);
    let mut rows: Vec<AnyElement> = ids
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            let active = app.active_deck_id == id;
            let id_click = id.clone();
            div()
                .id(("sub-deck", i))
                .w_full().px(px(10.0)).py(px(8.0)).rounded(px(8.0))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(12.8)).text_color(if active { p.accent } else { p.ink }).truncate().child(id))
                .when(active, |el| el.child(icon_svg("check", 13.5, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| { this.switch_deck(&id_click); cx.notify(); }))
                .into_any_element()
        })
        .collect();
    rows.push(div().h(px(1.0)).my(px(4.0)).bg(p.edge).into_any_element());
    rows.push(
        div()
            .id("sub-deck-clone")
            .w_full().px(px(10.0)).py(px(8.0)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
            .child(icon_svg("plus", 14.0, p.accent))
            .child(div().text_size(px(12.6)).text_color(p.ink).child(t(loc, "deck.clone_personal")))
            .on_click(cx.listener(|this, _, _, cx| { this.clone_active_deck_personal(); cx.notify(); }))
            .into_any_element(),
    );
    rows
}
