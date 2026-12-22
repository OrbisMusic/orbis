use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rgba, Styled, div, rgb};
use orbis_control::parse_slash_command;
use orbis_deck::{DeckSandbox, DeckTheme, SandboxOutput, ShaderMode, SlotKind};
use orbis_types::MeterTapSnapshot;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

mod nodes;

pub use nodes::materialize_virtual_node;

const WIDGET_EVAL_MIN_INTERVAL: Duration = Duration::from_millis(150);

struct CachedWidget {
    script_hash: [u8; 32],
    state_key: String,
    evaluated_at: Instant,
    output: SandboxOutput,
}

type PendingWidgetJob = ([u8; 32], String, String, String);

fn widget_cache() -> &'static Mutex<Option<CachedWidget>> {
    static CACHE: OnceLock<Mutex<Option<CachedWidget>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn pending_widget_job() -> &'static Mutex<Option<PendingWidgetJob>> {
    static PENDING: OnceLock<Mutex<Option<PendingWidgetJob>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(None))
}

static WORKER_ACTIVE: AtomicBool = AtomicBool::new(false);

fn eval_widget_cached(script: &str, state_json: &str, state_key: String, cx: &mut Context<'_, OrbisApp>) -> SandboxOutput {
    let hash = *blake3::hash(script.as_bytes()).as_bytes();
    let now = Instant::now();
    let mut fallback = SandboxOutput::default();
    if let Ok(g) = widget_cache().lock()
        && let Some(ref c) = *g
        && c.script_hash == hash
    {
        if c.state_key == state_key || now.saturating_duration_since(c.evaluated_at) < WIDGET_EVAL_MIN_INTERVAL {
            return c.output.clone();
        }
        fallback = c.output.clone();
    }
    if let Ok(mut pending) = pending_widget_job().lock() {
        *pending = Some((hash, state_key, script.to_string(), state_json.to_string()));
    }
    if WORKER_ACTIVE.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
        cx.spawn(async move |this, cx| {
            loop {
                let job = pending_widget_job().lock().ok().and_then(|mut g| g.take());
                let Some((job_hash, job_key, job_script, job_json)) = job else {
                    WORKER_ACTIVE.store(false, Ordering::Release);
                    let has_more = pending_widget_job().lock().is_ok_and(|g| g.is_some());
                    if has_more && WORKER_ACTIVE.compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
                        continue;
                    }
                    break;
                };
                let output = cx.background_executor().spawn(async move { DeckSandbox::default().render_widget(&job_script, &job_json) }).await;
                if let Ok(mut g) = widget_cache().lock() {
                    *g = Some(CachedWidget { script_hash: job_hash, state_key: job_key, evaluated_at: Instant::now(), output });
                }
                let _ = this.update(cx, |app, cx| app.invalidate(crate::region_views::Dirty::stage_page(), cx));
            }
        })
        .detach();
    }
    fallback
}

/// Applies a hot-swappable `DeckTheme` pack on top of the active GPUI palette (for non-default decks).
pub fn apply_deck_theme(base: Palette, deck_id: &str, theme: &DeckTheme, is_light: bool) -> Palette {
    if deck_id == "studio-reference" || is_light {
        return base;
    }
    let (accent, canvas, surface, ink, muted) =
        (rgb(theme.accent_hex), rgb(theme.canvas_hex), rgb(theme.surface_hex), rgb(theme.text_hex), rgb(theme.muted_hex));
    let vib = if theme.vibrancy_opacity.is_finite() { theme.vibrancy_opacity.clamp(0.45, 0.96) } else { 0.85 };
    Palette {
        accent,
        primary_btn: accent,
        canvas,
        card: surface,
        modal: surface,
        rail: surface,
        rail_glass: Rgba { a: vib, ..surface },
        active_glass: Rgba { a: 0.20, ..accent },
        badge_bg: Rgba { a: 0.16, ..accent },
        ink,
        muted,
        ..base
    }
}

/// Whether [`render_deck_stage_widgets`] draws anything; keep its slot kinds in step with that match.
pub fn has_deck_stage_widgets(app: &OrbisApp) -> bool {
    let bundle = &app.engine_ui.deck_bundle;
    let mut slots = Vec::new();
    bundle.layout.root.collect_visible_slots(&mut slots);
    slots.iter().any(|s| matches!(s, SlotKind::VuRack | SlotKind::Spectrum) || (matches!(s, SlotKind::JsWidget(_)) && bundle.widget_js.is_some()))
}

/// Renders active Chameleon `Orbis Deck` visual slots (`VuRack`, `Spectrum`, `JsWidget`) natively in GPUI.
pub fn render_deck_stage_widgets(app: &OrbisApp, snap: &MeterTapSnapshot, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let bundle = &app.engine_ui.deck_bundle;
    let mut visible_slots = Vec::new();
    bundle.layout.root.collect_visible_slots(&mut visible_slots);
    let (mut out, mut js_rendered) = (Vec::new(), 0usize);
    for (idx, slot) in visible_slots.iter().enumerate() {
        match slot {
            SlotKind::VuRack => {
                let card = match bundle.theme.shader_mode {
                    ShaderMode::RetroLcd => render_retro_lcd_strip(app, snap, p),
                    _ => render_analog_vu_card(&bundle.theme.name, snap, p, app.session.locale),
                };
                out.push(div().id(("deck-slot-vu", idx)).mb(p.px(14.0)).child(card).into_any_element());
            }
            SlotKind::Spectrum => {
                out.push(div().id(("deck-slot-spec", idx)).mb(p.px(14.0)).child(render_spectrum_canvas(snap.clone(), 48, p)).into_any_element())
            }
            SlotKind::JsWidget(_) if js_rendered < 2 => {
                if let Some(ref js) = bundle.widget_js {
                    js_rendered += 1;
                    out.push(render_sandboxed_widget(app, js, snap, p, cx));
                }
            }
            _ => {}
        }
    }
    if let Some(ref js) = bundle.widget_js
        && js_rendered == 0
    {
        out.push(render_sandboxed_widget(app, js, snap, p, cx));
    }
    out
}

pub(crate) fn render_sandboxed_widget(app: &OrbisApp, script: &str, snap: &MeterTapSnapshot, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
    })
    .to_string();
    let state_key = format!(
        "{}|{}|{}|{}|{}|{:?}|{:.0}|{:.1}|{:.1}",
        app.is_playing(),
        title,
        artist,
        app.session.volume,
        app.active_deck_id,
        tier,
        app.session.elapsed,
        snap.peak_linear[0],
        snap.peak_linear[1]
    );
    let evaluated = eval_widget_cached(script, &state_json, state_key, cx);
    let radius = app.engine_ui.deck_bundle.theme.corner_radius_px;
    let r = if radius.is_finite() { radius.clamp(4.0, 24.0) } else { 12.0 };
    div()
        .mb(p.px(14.0))
        .p(p.px(12.0))
        .rounded(p.r(r))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .child(materialize_virtual_node(&evaluated.node, "w", snap, p, app.session.locale, cx))
        .into_any_element()
}

impl OrbisApp {
    /// Strict sandboxed command dispatcher for QuickJS Deck widgets — never invokes AI, `/remote`, or `/import`.
    pub fn run_widget_command(&mut self, raw: &str, _cx: &mut Context<'_, Self>) {
        if !orbis_deck::is_safe_widget_command(raw) {
            return;
        }
        if raw.trim().eq_ignore_ascii_case("/lens") {
            self.refresh_lens();
            self.modal = Some(ModalKind::FacetLens);
        } else if let Some(parsed) = parse_slash_command(raw) {
            self.run_slash_command(parsed, true);
        }
    }
}
