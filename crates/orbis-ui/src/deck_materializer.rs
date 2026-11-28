use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, rgb,
};
use orbis_control::parse_slash_command;
use orbis_deck::{DeckSandbox, DeckTheme, SandboxOutput, ShaderMode, SlotKind, VirtualNode};
use orbis_types::{DspConfig, MeterTapSnapshot, OrbisCommand};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_RENDER_DEPTH: usize = 16;
const MAX_RENDER_NODES: usize = 128;
const WIDGET_EVAL_MIN_INTERVAL: Duration = Duration::from_millis(150);

struct CachedWidget { script_hash: [u8; 32], state_key: String, evaluated_at: Instant, output: SandboxOutput }

fn widget_cache() -> &'static Mutex<Option<CachedWidget>> {
    static CACHE: OnceLock<Mutex<Option<CachedWidget>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn eval_widget_cached(script: &str, state_json: &str, state_key: String) -> SandboxOutput {
    let hash = *blake3::hash(script.as_bytes()).as_bytes();
    let now = Instant::now();
    if let Ok(g) = widget_cache().lock()
        && let Some(ref c) = *g
        && c.script_hash == hash
        && (c.state_key == state_key || now.saturating_duration_since(c.evaluated_at) < WIDGET_EVAL_MIN_INTERVAL)
    {
        return c.output.clone();
    }
    let output = DeckSandbox::default().render_widget(script, state_json);
    if let Ok(mut g) = widget_cache().lock() {
        *g = Some(CachedWidget { script_hash: hash, state_key, evaluated_at: now, output: output.clone() });
    }
    output
}

/// Applies a hot-swappable `DeckTheme` pack on top of the active GPUI palette (for non-default decks).
pub fn apply_deck_theme(base: Palette, deck_id: &str, theme: &DeckTheme, is_light: bool) -> Palette {
    if deck_id == "studio-reference" || is_light { return base; }
    let (accent, canvas, surface, ink, muted) = (rgb(theme.accent_hex), rgb(theme.canvas_hex), rgb(theme.surface_hex), rgb(theme.text_hex), rgb(theme.muted_hex));
    let vib = if theme.vibrancy_opacity.is_finite() { theme.vibrancy_opacity.clamp(0.45, 0.96) } else { 0.85 };
    Palette {
        accent, primary_btn: accent, canvas, card: surface, modal: surface, rail: surface,
        rail_glass: Rgba { a: vib, ..surface }, active_glass: Rgba { a: 0.20, ..accent },
        badge_bg: Rgba { a: 0.16, ..accent }, ink, muted, ..base
    }
}

/// Renders active Chameleon `Orbis Deck` visual slots (`VuRack`, `Spectrum`, `JsWidget`) natively in GPUI.
pub fn render_deck_stage_widgets(app: &OrbisApp, snap: &MeterTapSnapshot, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let bundle = &app.engine_ui.deck_bundle;
    let mut visible_slots = Vec::new();
    bundle.layout.root.collect_visible_slots(&mut visible_slots);
    let (mut out, mut js_rendered) = (Vec::new(), 0usize);
    for (idx, slot) in visible_slots.iter().enumerate() {
        match slot {
            SlotKind::VuRack => {
                let card = match bundle.theme.shader_mode {
                    ShaderMode::RetroLcd => render_retro_lcd_strip(app, snap, p),
                    _ => render_analog_vu_card(&bundle.theme.name, snap, p),
                };
                out.push(div().id(("deck-slot-vu", idx)).mb(px(14.0)).child(card).into_any_element());
            }
            SlotKind::Spectrum => out.push(div().id(("deck-slot-spec", idx)).mb(px(14.0)).child(render_spectrum_canvas(snap.clone(), 48, p)).into_any_element()),
            SlotKind::JsWidget(_) if js_rendered < 2 => {
                if let Some(ref js) = bundle.widget_js {
                    js_rendered += 1;
                    out.push(render_sandboxed_widget(app, js, snap, p, cx));
                }
            }
            _ => {}
        }
    }
    if let Some(ref js) = bundle.widget_js && js_rendered == 0 {
        out.push(render_sandboxed_widget(app, js, snap, p, cx));
    }
    out
}

pub(crate) fn render_sandboxed_widget(app: &OrbisApp, script: &str, snap: &MeterTapSnapshot, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let cur = app.current_track();
    let title = cur.map(|t| t.title.as_str()).unwrap_or("Orbis Ready");
    let artist = cur.map(|t| t.artist.as_str()).unwrap_or("");
    let tier = cur.map_or(orbis_types::IntegrityTier::BitPerfect, |t| {
        app.audio.build_ledger(t, &app.session.dsp, app.session.volume_mode, app.session.volume).derive_tier()
    });
    // Shape must match `OrbisWidgetState` in orbis_deck::ORBIS_DECK_DTS / PREVIEW_STATE_JSON.
    let state_json = serde_json::json!({
        "playing": app.is_playing(), "elapsed": app.session.elapsed, "duration": cur.map_or(0.0, |t| t.duration),
        "volume": app.session.volume, "trackTitle": title, "trackArtist": artist,
        "format": cur.map_or("", |t| t.format.as_str()), "sampleRate": cur.map_or(0, |t| t.sample_rate),
        "integrityTier": tier, "peakL": snap.peak_linear[0], "peakR": snap.peak_linear[1],
        "activeDeck": app.active_deck_id,
    }).to_string();
    let state_key = format!("{}|{}|{}|{}|{}|{:?}|{:.0}|{:.1}|{:.1}", app.is_playing(), title, artist, app.session.volume, app.active_deck_id, tier, app.session.elapsed, snap.peak_linear[0], snap.peak_linear[1]);
    let evaluated = eval_widget_cached(script, &state_json, state_key);
    let radius = app.engine_ui.deck_bundle.theme.corner_radius_px;
    let r = if radius.is_finite() { radius.clamp(4.0, 24.0) } else { 12.0 };
    div()
        .mb(px(14.0)).p(px(12.0)).rounded(px(r)).bg(p.card).border_1().border_color(p.edge)
        .child(materialize_virtual_node(&evaluated.node, "w", snap, p, cx))
        .into_any_element()
}

/// Materializes a QuickJS `VirtualNode` tree directly into 100% native 120Hz GPUI elements (zero WebView).
pub fn materialize_virtual_node(node: &VirtualNode, path: &str, snap: &MeterTapSnapshot, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let mut budget = MAX_RENDER_NODES;
    materialize_inner(node, path, 0, &mut budget, snap, p, cx)
}

fn materialize_inner(node: &VirtualNode, path: &str, depth: usize, budget: &mut usize, snap: &MeterTapSnapshot, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    if depth > MAX_RENDER_DEPTH || *budget == 0 {
        return div().into_any_element();
    }
    *budget -= 1;
    match node {
        VirtualNode::Flex { direction, gap, children } => {
            let g = if gap.is_finite() { gap.clamp(0.0, 48.0) } else { 8.0 };
            let mut el = div().flex().gap(px(g));
            el = if direction.eq_ignore_ascii_case("row") { el.flex_row().items_center() } else { el.flex_col() };
            for (i, child) in children.iter().enumerate() {
                if *budget == 0 { break; }
                el = el.child(materialize_inner(child, &format!("{path}-{i}"), depth + 1, budget, snap, p, cx));
            }
            el.into_any_element()
        }
        VirtualNode::Text { value, size, accent } => {
            let sz = if size.is_finite() { size.clamp(9.0, 36.0) } else { 13.0 };
            div().text_size(px(sz)).text_color(if *accent { p.accent } else { p.ink }).child(value.clone()).into_any_element()
        }
        VirtualNode::VirtualList { items, row_height } => {
            let h = if row_height.is_finite() { row_height.clamp(20.0, 64.0) } else { 28.0 };
            div().flex().flex_col().gap(px(4.0)).children(items.iter().take(24).map(|item| {
                div().h(px(h)).px(px(8.0)).rounded(px(6.0)).bg(p.canvas).flex().items_center().text_size(px(12.5)).text_color(p.ink).child(item.clone())
            })).into_any_element()
        }
        VirtualNode::Slider { label, value, min, max, command } => {
            let span = (max - min).abs().max(1e-3);
            let raw = (value - min) / span;
            let frac = if raw.is_finite() { raw.clamp(0.0, 1.0) } else { 0.0 };
            let cmd = command.clone();
            div().id(SharedString::from(format!("deck-sl-{path}")))
                .flex().items_center().gap(px(10.0)).cursor_pointer()
                .child(div().text_size(px(12.0)).text_color(p.subtle).child(label.clone()))
                .child(div().flex_1().h(px(6.0)).rounded(px(999.0)).bg(p.canvas).child(div().h_full().w(gpui::relative(frac)).rounded(px(999.0)).bg(p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| { this.run_widget_command(&cmd, cx); cx.notify(); }))
                .into_any_element()
        }
        VirtualNode::RotaryKnob { label, value, unit, command } => {
            let cmd = command.clone();
            let v = if value.is_finite() { *value } else { 0.0 };
            div().id(SharedString::from(format!("deck-knob-{path}")))
                .px(px(12.0)).py(px(8.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.edge)
                .flex().flex_col().items_center().gap(px(3.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                .child(div().text_size(px(10.5)).text_color(p.muted).child(label.clone()))
                .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!("{v:.1}{unit}")))
                .on_click(cx.listener(move |this, _, _, cx| { this.run_widget_command(&cmd, cx); cx.notify(); }))
                .into_any_element()
        }
        VirtualNode::VuMeter { label } => render_analog_vu_card(if label.is_empty() { "VU METER" } else { label }, snap, p),
        VirtualNode::SpectrumBar { bins } => render_spectrum_canvas(snap.clone(), usize::from((*bins).clamp(4, 64)), p),
        VirtualNode::ActionButton { label, command } => {
            let cmd = command.clone();
            div().id(SharedString::from(format!("deck-btn-{path}")))
                .h(px(30.0)).px(px(13.0)).rounded(px(999.0)).bg(p.active_bg).border_1().border_color(p.accent)
                .flex().items_center().justify_center().cursor_pointer()
                .text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent)
                .child(label.clone())
                .on_click(cx.listener(move |this, _, _, cx| { this.run_widget_command(&cmd, cx); cx.notify(); }))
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
    /// Strict sandboxed command dispatcher for QuickJS Deck widgets — never invokes AI, `/remote`, or `/import`.
    pub fn run_widget_command(&mut self, raw: &str, _cx: &mut Context<Self>) {
        if !orbis_deck::is_safe_widget_command(raw) { return; }
        match raw.trim().to_ascii_lowercase().as_str() {
            "/peq warm" => { self.apply_dsp(DspConfig::warm_late_night()); return; }
            "/peq bypass" => { self.apply_dsp(DspConfig::default()); return; }
            "/lens" => { self.refresh_lens(); self.modal = Some(ModalKind::FacetLens); return; }
            _ => {}
        }
        if let Some(parsed) = parse_slash_command(raw) {
            match parsed {
                OrbisCommand::Play => if !self.is_playing() { self.toggle_play(); },
                OrbisCommand::Pause => if self.is_playing() { self.toggle_play(); },
                OrbisCommand::TogglePlay => self.toggle_play(),
                OrbisCommand::Next => self.move_track(1, false),
                OrbisCommand::Prev => self.move_track(-1, false),
                OrbisCommand::Seek { seconds } => self.seek_to(seconds),
                OrbisCommand::SetVolume { volume } => self.set_volume(volume),
                OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
                _ => {}
            }
        }
    }

    pub fn clone_active_deck_personal(&mut self) {
        let Some(ref store) = self.engine_ui.deck_store else { return };
        let base_slug = format!("{}-custom", self.active_deck_id.trim_start_matches("personal/"));
        let layout = self.engine_ui.deck_bundle.layout.clone_personal(&base_slug);
        let theme = self.engine_ui.deck_bundle.theme.clone();
        let js = self.engine_ui.deck_bundle.widget_js.as_deref();
        match store.save_new_personal(&base_slug, layout, theme, js) {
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
    let ids = app.engine_ui.deck_store.as_ref().map(|s| s.list_ids())
        .unwrap_or_else(|| vec!["studio-reference".into(), "analog-vu-rack".into(), "compact-bar".into(), "retro-rack".into()]);
    let mut rows: Vec<AnyElement> = ids.into_iter().enumerate().map(|(i, id)| {
        let active = app.active_deck_id == id;
        let id_click = id.clone();
        div().id(("sub-deck", i)).w_full().px(px(10.0)).py(px(8.0)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer().when(active, |el| el.bg(p.active_glass)).hover(|s| s.bg(p.active_glass))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(12.8)).text_color(if active { p.accent } else { p.ink }).truncate().child(id))
            .when(active, |el| el.child(icon_svg("check", 13.5, p.accent)))
            .on_click(cx.listener(move |this, _, _, cx| { this.switch_deck(&id_click); cx.notify(); }))
            .into_any_element()
    }).collect();
    rows.push(div().h(px(1.0)).my(px(4.0)).bg(p.edge).into_any_element());
    rows.push(
        div().id("sub-deck-clone").w_full().px(px(10.0)).py(px(8.0)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
            .child(icon_svg("plus", 14.0, p.accent))
            .child(div().text_size(px(12.6)).text_color(p.ink).child(t(loc, "deck.clone_personal")))
            .on_click(cx.listener(|this, _, _, cx| { this.clone_active_deck_personal(); cx.notify(); }))
            .into_any_element(),
    );
    rows
}
