//! Maps every Layout v2 `NativeSlot` onto the existing native Rust renderers.

use crate::assets::icon_svg;
use crate::hero::render_hero;
use crate::i18n::t;
use crate::mini_player::render_mini_player;
use crate::native_stage::{render_page, render_stage};
use crate::peq_canvas::render_peq_canvas;
use crate::player_bar::render_player_bar;
use crate::shelf::render_shelf;
use crate::sidebar::render_sidebar;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_up_next;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas};
use crate::wave_canvas::render_waveform_seekbar;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_deck::{NativeSlot, ShaderMode};
use orbis_types::MeterTapSnapshot;
use std::time::Instant;

/// How the host places a native slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotSurface {
    /// Hoisted to a window overlay (transparent titlebar over full-size content).
    Overlay,
    /// Self-sized chrome driven by `LayoutMetrics` (sidebar width, player height).
    Chrome,
    /// Active nav router.
    Stage,
    /// A fixed nav page.
    Page(ActiveNav),
    /// The playlist currently open in `app.nav`.
    Playlist,
    /// Inline widget sized by its block.
    Widget,
    Empty,
}

/// Exhaustive slot classification; adding a `NativeSlot` variant fails to compile here.
pub fn classify_slot(slot: NativeSlot) -> SlotSurface {
    use NativeSlot as S;
    match slot {
        S::Titlebar => SlotSurface::Overlay,
        S::Sidebar | S::PlayerBar => SlotSurface::Chrome,
        S::Stage => SlotSurface::Stage,
        S::Home => SlotSurface::Page(ActiveNav::Home),
        S::Tracks => SlotSurface::Page(ActiveNav::Tracks),
        S::Albums => SlotSurface::Page(ActiveNav::Albums),
        S::Genres => SlotSurface::Page(ActiveNav::Genres),
        S::Queue => SlotSurface::Page(ActiveNav::Queue),
        S::History => SlotSurface::Page(ActiveNav::History),
        S::Favorites => SlotSurface::Page(ActiveNav::Favorites),
        S::ListenLater => SlotSurface::Page(ActiveNav::ListenLater),
        S::Settings => SlotSurface::Page(ActiveNav::Settings),
        S::Playlist => SlotSurface::Playlist,
        S::Hero
        | S::Shelf
        | S::UpNext
        | S::VuRack
        | S::Spectrum
        | S::Waveform
        | S::Peq
        | S::LensDrawer
        | S::FidelityPill
        | S::MiniPlayer
        | S::ClassicAmp
        | S::FloatAmp
        | S::CobaltAmp
        | S::BoomboxAmp
        | S::PocketAmp
        | S::HeadAmp => SlotSurface::Widget,
        S::Empty => SlotSurface::Empty,
    }
}

/// Renders `slot` natively; `None` when it is hidden by current settings/metrics.
pub fn render_native_slot(app: &OrbisApp, slot: NativeSlot, p: Palette, live_meter: &MeterTapSnapshot, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let slots = app.session.slots;
    let surface = classify_slot(slot);
    // Karaoke covers the stage: don't rebuild the hidden page (album grid, track table) every frame.
    if app.karaoke_open && matches!(surface, SlotSurface::Stage | SlotSurface::Page(_) | SlotSurface::Playlist) {
        return Some(div().flex_1().size_full().into_any_element());
    }
    match surface {
        SlotSurface::Overlay | SlotSurface::Empty => return None,
        SlotSurface::Stage => return Some(render_stage(app, p, live_meter, cx)),
        SlotSurface::Page(nav) => return Some(render_page(app, &nav, p, live_meter, cx)),
        SlotSurface::Playlist => {
            let nav = app.nav.clone();
            return matches!(nav, ActiveNav::Playlist(_)).then(|| render_page(app, &nav, p, live_meter, cx));
        }
        SlotSurface::Chrome | SlotSurface::Widget => {}
    }
    let theme = &app.engine_ui.deck_bundle.theme;
    match slot {
        NativeSlot::Sidebar => app.layout.sidebar_pinned().then(|| render_sidebar(app, p, cx)),
        NativeSlot::PlayerBar => Some(render_player_bar(app, p, cx)),
        NativeSlot::Hero => slots.show_hero.then(|| render_hero(app, false, p, cx)),
        NativeSlot::Shelf => slots.show_shelf.then(|| render_shelf(app, p, cx)),
        NativeSlot::UpNext => slots.show_up_next.then(|| render_up_next(app, p, cx)),
        NativeSlot::VuRack => Some(match theme.shader_mode {
            ShaderMode::RetroLcd => render_retro_lcd_strip(app, live_meter, p),
            _ => render_analog_vu_card(&theme.name, live_meter, p, app.session.locale),
        }),
        NativeSlot::Spectrum => Some(render_spectrum_canvas(live_meter.clone(), 48, p)),
        NativeSlot::Waveform => Some(render_waveform(app, p, cx)),
        NativeSlot::Peq => Some(render_peq_canvas(&app.session.dsp.bands, app.engine_ui.peq_selected_band, app.audio.device_rate, p, cx)),
        NativeSlot::LensDrawer => Some(pill("slot-lens", t(app.session.locale, "lens.title"), p, cx, |a| {
            a.refresh_lens();
            a.modal = Some(ModalKind::FacetLens);
        })),
        NativeSlot::FidelityPill => {
            Some(pill("slot-fidelity", t(app.session.locale, "widgets.kind_fidelity"), p, cx, |a| a.modal = Some(ModalKind::FidelityLedger)))
        }
        NativeSlot::MiniPlayer | NativeSlot::BoomboxAmp | NativeSlot::PocketAmp | NativeSlot::HeadAmp => Some(render_mini_player(app, p, Instant::now(), cx)),
        NativeSlot::ClassicAmp | NativeSlot::FloatAmp | NativeSlot::CobaltAmp => Some(crate::amp::render_library(app, p, cx)),
        _ => None,
    }
}

/// Waveform seekbar for the current track (native primitive shared with mods).
pub fn render_waveform(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let Some(cur) = app.current_track() else {
        return div().h(p.px(21.0)).into_any_element();
    };
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    div().flex().w_full().child(render_waveform_seekbar(app.current_wave().to_vec(), progress, p, cx)).into_any_element()
}

fn pill(id: &'static str, label: &'static str, p: Palette, cx: &mut Context<'_, OrbisApp>, on_click: impl Fn(&mut OrbisApp) + 'static) -> AnyElement {
    div()
        .id(id)
        .px(p.px(12.0))
        .py(p.px(6.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("audio-lines", p.m.zoom * 12.5, p.accent))
        .child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(label))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_click(this);
            this.invalidate_each(crate::region_views::Dirty::modal(), cx);
            this.invalidate(crate::region_views::Dirty::Nav, cx);
        }))
        .into_any_element()
}
