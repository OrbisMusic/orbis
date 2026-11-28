use crate::deck_materializer::render_sandboxed_widget;
use crate::hero::render_hero;
use crate::i18n::t;
use crate::player_bar::render_player_bar;
use crate::shelf::render_shelf;
use crate::sidebar::render_sidebar;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_up_next;
use crate::vu_spectrum_canvas::{
    render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas,
};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div,
};
use orbis_deck::{ShaderMode, SlotKind};
use orbis_types::MeterTapSnapshot;

pub(super) fn render_slot(
    app: &OrbisApp,
    id: &str,
    slot: &SlotKind,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let (slots, bundle) = (app.session.slots, &app.engine_ui.deck_bundle);
    match slot {
        SlotKind::Sidebar => app
            .layout
            .sidebar_pinned()
            .then(|| render_sidebar(app, p, cx)),
        SlotKind::PlayerBar => Some(render_player_bar(app, p, cx)),
        SlotKind::Hero => slots.show_hero.then(|| render_hero(app, p, cx)),
        SlotKind::Shelf => slots.show_shelf.then(|| render_shelf(app, p, cx)),
        SlotKind::UpNext => slots.show_up_next.then(|| render_up_next(app, p, cx)),
        SlotKind::VuRack => {
            let card = match bundle.theme.shader_mode {
                ShaderMode::RetroLcd => render_retro_lcd_strip(app, live_meter, p),
                _ => render_analog_vu_card(&bundle.theme.name, live_meter, p),
            };
            Some(
                div()
                    .id(SharedString::from(format!("slot-vu-{id}")))
                    .w_full()
                    .min_w(p.px(0.0))
                    .mb(p.px(14.0))
                    .child(card)
                    .into_any_element(),
            )
        }
        SlotKind::Spectrum => Some(
            div()
                .id(SharedString::from(format!("slot-sp-{id}")))
                .w_full()
                .min_w(p.px(0.0))
                .mb(p.px(14.0))
                .child(render_spectrum_canvas(live_meter.clone(), 48, p))
                .into_any_element(),
        ),
        SlotKind::JsWidget(_) => bundle
            .widget_js
            .as_deref()
            .map(|js| render_sandboxed_widget(app, js, live_meter, p, cx)),
        SlotKind::LensDrawer => Some(
            div()
                .id(SharedString::from(format!("slot-lens-{id}")))
                .w_full()
                .min_w(p.px(0.0))
                .mb(p.px(12.0))
                .px(p.px(14.0))
                .py(p.px(10.0))
                .rounded(p.r(10.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(
                    div()
                        .text_size(p.text(12.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(app.session.locale, "lens.title")),
                )
                .child(
                    div()
                        .text_size(p.text(11.6))
                        .text_color(p.accent)
                        .child(t(app.session.locale, "queue.open_lens")),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_lens();
                    this.modal = Some(ModalKind::FacetLens);
                    cx.notify();
                }))
                .into_any_element(),
        ),
        SlotKind::Titlebar => None,
    }
}
