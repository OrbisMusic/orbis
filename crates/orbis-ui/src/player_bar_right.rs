//! Right cluster of the player bar: queue shortcut, karaoke / visualizer / spectrogram toggles and the fidelity pill.
use crate::assets::icon_svg;
use crate::i18n::{t, tier_badge};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{FidelityLedger, Track};

/// Which toggles show beside the queue button: karaoke, visualizer, spectrogram.
fn toggles(app: &OrbisApp) -> [bool; 3] {
    let viz = crate::visualizer::VisualizerState::AVAILABLE && app.session.visualizer_enabled && !app.audio.is_remote();
    [app.current_track_has_lyrics(), viz, app.session.slots.player_spectrogram]
}

/// Whether the output clipped, and the pill's tier label (the core's ledger, else one derived from the track).
fn badge(app: &OrbisApp, cur: &Track) -> (bool, &'static str) {
    let read = |l: &FidelityLedger| (l.clipped_samples > 0, tier_badge(app.session.locale, l.derive_tier()));
    match &app.audio.last_ledger {
        Some(l) => read(l),
        None => read(&app.audio.build_ledger(cur, &app.session.dsp, app.session.volume_mode, app.session.volume)),
    }
}

fn cluster(p: Palette) -> Div {
    div().flex_shrink_0().flex().items_center().justify_end().gap(p.px(8.0))
}

fn buttons(p: Palette) -> Div {
    div().flex().items_center().gap(p.px(2.0))
}

/// Background, border and ink of the fidelity pill.
fn pill_colors(clipped: bool, p: Palette) -> (Rgba, Rgba, Rgba) {
    if clipped { (gpui::rgba(0xef444424), gpui::rgba(0xef4444cc), gpui::rgba(0xf87171ff)) } else { (p.badge_bg, p.badge_border, p.accent) }
}

fn pill(clipped: bool, tier_label: &'static str, hide_text: bool, p: Palette) -> Div {
    let (p_bg, p_bd, p_fg) = pill_colors(clipped, p);
    div()
        .px(p.px(if hide_text { 8.0 } else { 9.0 }))
        .py(p.px(4.5))
        .rounded(p.r(999.0))
        .bg(p_bg)
        .border(p.bw())
        .border_color(p_bd)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .when(clipped, |el| el.child(div().size(p.px(6.0)).rounded(p.r(999.0)).bg(gpui::rgba(0xef4444ff))))
        .child(icon_svg("audio-lines", 12.5 * p.m.zoom, p_fg))
        .when(!hide_text, |el| {
            el.child(div().text_size(p.text(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(p_fg).child(if clipped { "CLIP" } else { tier_label }))
        })
}

fn clip_button(p: Palette) -> Div {
    div()
        .px(p.px(8.0))
        .py(p.px(4.5))
        .rounded(p.r(999.0))
        .bg(gpui::rgba(0xef444424))
        .border(p.bw())
        .border_color(gpui::rgba(0xef4444cc))
        .text_size(p.text(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::rgba(0xf87171ff))
        .child("−3 dB")
}

/// The cluster's boxes with its text laid out but not painted: it sizes the cluster exactly as the drawn one.
pub(crate) fn right_sizer(app: &OrbisApp, cur: &Track, p: Palette) -> Div {
    let (clipped, tier_label) = badge(app, cur);
    let shown = 1 + toggles(app).into_iter().filter(|on| *on).count();
    cluster(p)
        .child(buttons(p).children((0..shown).map(|_| div().size(p.px(31.0)))))
        .child(pill(clipped, tier_label, app.layout.player_hide_badge_text(), p).invisible())
        .when(clipped, |el| el.child(clip_button(p).invisible()))
}

/// A round 31pt toggle, lit while `on`.
fn toggle(id: &'static str, icon: &'static str, tip: impl Into<gpui::SharedString>, on: bool, p: Palette) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .icon_tip(tip, p)
        .size(p.px(31.0))
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if on { p.active_glass } else { gpui::rgba(0x00000000) })
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg(icon, 15.5 * p.m.zoom, if on { p.accent } else { p.subtle }))
}

pub(crate) fn render_right(app: &OrbisApp, cur: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let [has_lyrics, viz, spectro] = toggles(app);
    let (clipped, tier_label) = badge(app, cur);
    let (_, _, p_fg) = pill_colors(clipped, p);
    let viz_tip = match app.shortcut_chord("app.visualizer") {
        Some(c) => format!("{} {}", t(loc, "tip.visualizer"), crate::shortcuts::display(&c)),
        None => t(loc, "tip.visualizer").to_string(),
    };
    let spectro_on = app.spectro_drawer.open && app.spectro_drawer.track_id.as_deref() == Some(cur.id.as_str());
    let cur_id = cur.id.clone();
    let fidelity = pill(clipped, tier_label, app.layout.player_hide_badge_text(), p).id("btn-fidelity-pill").cursor_pointer();
    cluster(p)
        .size_full()
        .child(
            buttons(p)
                .child(toggle("btn-player-queue", "list-music", t(loc, "nav.queue"), app.nav == ActiveNav::Queue, p).on_click(cx.listener(|this, _, _, cx| {
                    if this.nav == ActiveNav::Queue {
                        this.go_home();
                    } else {
                        this.open_queue();
                    }
                    this.invalidate(Dirty::Nav, cx);
                })))
                .when(has_lyrics, |el| {
                    el.child(toggle("btn-player-karaoke", "mic-vocal", t(loc, "tip.karaoke"), app.karaoke_open, p).on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_karaoke(cx);
                        this.invalidate_each([Dirty::Layer(LayerKind::Karaoke), Dirty::player_right(), Dirty::Layer(LayerKind::Titlebar)], cx);
                    })))
                })
                .when(viz, |el| {
                    el.child(toggle("btn-player-visualizer", "aperture", viz_tip, app.visualizer.open, p).on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_visualizer();
                        this.invalidate_each([Dirty::Layer(LayerKind::VizOverlay), Dirty::player_right()], cx);
                    })))
                })
                .when(spectro, |el| {
                    el.child(toggle("btn-player-spectrogram", "activity", t(loc, "tip.spectrogram"), spectro_on, p).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.open_spectrogram(&cur_id);
                            this.invalidate_each([Dirty::Layer(LayerKind::VizOverlay), Dirty::player_right()], cx);
                        },
                    )))
                }),
        )
        .child(fidelity.hover(move |s| s.border_color(p_fg)).on_click(cx.listener(|this, _, _, cx| {
            this.modal = Some(ModalKind::FidelityLedger);
            this.invalidate_each(Dirty::modal(), cx);
        })))
        .when(clipped, |el| {
            el.child(clip_button(p).id("btn-clip-headroom").cursor_pointer().hover(|s| s.bg(gpui::rgba(0xef444444))).on_click(cx.listener(|this, _, _, cx| {
                this.lower_headroom();
                this.invalidate(Dirty::Fidelity, cx);
            })))
        })
        .into_any_element()
}
