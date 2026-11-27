use crate::albums::render_albums_page;
use crate::artists::render_artists_page;
use crate::deck_materializer::render_sandboxed_widget;
use crate::favorites::render_favorites_page;
use crate::genres::render_genres_page;
use crate::hero::render_hero;
use crate::history::render_history_page;
use crate::i18n::t;
use crate::listen_later::render_listen_later_page;
use crate::player_bar::render_player_bar;
use crate::playlist::render_playlist_page;
use crate::queue::render_queue_page;
use crate::search::render_search_page;
use crate::settings::render_settings_page;
use crate::shelf::render_shelf;
use crate::sidebar::render_sidebar;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::topbar::render_topbar;
use crate::track_list::render_up_next;
use crate::tracks::render_tracks_page;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px, relative,
};
use orbis_deck::{DeckLayout, DockSide, LayoutNode, ShaderMode, SlotKind, SplitDir};
use orbis_types::MeterTapSnapshot;

const MAX_LAYOUT_DEPTH: usize = 16;
const MAX_LAYOUT_NODES: usize = 64;
const MAX_JS_WIDGETS: usize = 2;

struct LayoutBudget {
    nodes: usize,
    js_widgets: usize,
}

impl LayoutBudget {
    fn new() -> Self { Self { nodes: MAX_LAYOUT_NODES, js_widgets: MAX_JS_WIDGETS } }
}

/// Returns whether the active `DeckLayout` tree exposes a visible `Sidebar` slot.
pub fn layout_has_sidebar(layout: &DeckLayout) -> bool {
    let mut slots = Vec::new();
    layout.root.collect_visible_slots(&mut slots);
    slots.iter().any(|s| matches!(s, SlotKind::Sidebar))
}

/// Recursively renders the entire GPUI window shell from `DeckLayout` (`Split`, `Stack`, `Dock`, `Overlay`, `Slot`).
pub fn render_deck_window(
    app: &OrbisApp,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    meter_snap: Option<MeterTapSnapshot>,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let bundle = &app.engine_ui.deck_bundle;
    let mut slots = Vec::new();
    bundle.layout.root.collect_visible_slots(&mut slots);
    let extra_spec = meter_snap.filter(|_| !slots.iter().any(|s| matches!(s, SlotKind::Spectrum)));
    let trailing_js = bundle.widget_js.as_deref().filter(|_| !slots.iter().any(|s| matches!(s, SlotKind::JsWidget(_))));
    let mut budget = LayoutBudget::new();

    match &bundle.layout.root {
        LayoutNode::Split { direction: SplitDir::Vertical, visible: true, children, .. } => {
            render_vertical_shell(app, children, p, live_meter, extra_spec, trailing_js, &mut budget, cx)
        }
        LayoutNode::Stack { visible: true, children, .. } => {
            render_stack_shell(app, children, p, live_meter, trailing_js, &mut budget, cx)
        }
        other => {
            let body = render_node(app, other, p, live_meter, 0, &mut budget, cx).unwrap_or_else(|| div().flex_1().bg(p.canvas).into_any_element());
            div().relative().flex_1().min_h(px(0.0)).w_full().flex().flex_col().child(body).into_any_element()
        }
    }
}

fn render_stack_shell(
    app: &OrbisApp,
    children: &[LayoutNode],
    p: Palette,
    live_meter: &MeterTapSnapshot,
    trailing_js: Option<&str>,
    budget: &mut LayoutBudget,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (mut top_bars, mut stage, mut bottom_bars) = (Vec::new(), Vec::new(), Vec::new());
    for ch in children {
        if let Some(el) = render_node(app, ch, p, live_meter, 1, budget, cx) {
            if matches!(ch, LayoutNode::Slot { slot: SlotKind::PlayerBar, .. }) {
                if stage.is_empty() && app.nav == ActiveNav::Home { top_bars.push(el); } else { bottom_bars.push(el); }
            } else {
                stage.push(el);
            }
        }
    }
    if let Some(js) = trailing_js && budget.js_widgets > 0 {
        budget.js_widgets -= 1;
        stage.push(render_sandboxed_widget(app, js, live_meter, p, cx));
    }
    let center = if app.nav == ActiveNav::Home {
        div().id("deck-stack-stage").flex_1().min_h(px(0.0)).w_full().bg(p.canvas)
            .px(px(app.layout.main_pad_x)).pt(px(52.0)).pb(px(16.0))
            .overflow_y_scroll()
            .child(div().w_full().min_w(px(0.0)).flex().flex_col().gap(px(14.0)).children(stage))
            .into_any_element()
    } else {
        render_subpage_stage(app, p, cx)
    };
    div().relative().flex_1().min_h(px(0.0)).w_full().flex().flex_col()
        .children(top_bars).child(center).children(bottom_bars).into_any_element()
}

fn render_vertical_shell(
    app: &OrbisApp,
    children: &[LayoutNode],
    p: Palette,
    live_meter: &MeterTapSnapshot,
    extra_spec: Option<MeterTapSnapshot>,
    trailing_js: Option<&str>,
    budget: &mut LayoutBudget,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let (mut top_b, mut left_d, mut right_d, mut centers, mut bot_b, mut overlays) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for ch in children {
        match ch {
            LayoutNode::Dock { side: DockSide::Left, visible: true, .. } => if let Some(e) = render_node(app, ch, p, live_meter, 1, budget, cx) { left_d.push(e); },
            LayoutNode::Dock { side: DockSide::Right, visible: true, .. } => if let Some(e) = render_node(app, ch, p, live_meter, 1, budget, cx) { right_d.push(e); },
            LayoutNode::Dock { side: DockSide::Top, visible: true, .. } => if let Some(e) = render_node(app, ch, p, live_meter, 1, budget, cx) { top_b.push(e); },
            LayoutNode::Dock { side: DockSide::Bottom, visible: true, .. } => if let Some(e) = render_node(app, ch, p, live_meter, 1, budget, cx) { bot_b.push(e); },
            LayoutNode::Overlay { visible: true, .. } => if let Some(e) = render_node(app, ch, p, live_meter, 1, budget, cx) { overlays.push(e); },
            LayoutNode::Slot { slot: SlotKind::PlayerBar, .. } => if let Some(e) = render_node(app, ch, p, live_meter, 1, budget, cx) {
                if centers.is_empty() { top_b.push(e); } else { bot_b.push(e); }
            },
            node => centers.push(node),
        }
    }
    let center = if app.nav == ActiveNav::Home {
        let mut content: Vec<AnyElement> = centers.into_iter().filter_map(|n| render_node(app, n, p, live_meter, 1, budget, cx)).collect();
        if let Some(js) = trailing_js && budget.js_widgets > 0 {
            budget.js_widgets -= 1;
            content.push(render_sandboxed_widget(app, js, live_meter, p, cx));
        }
        div().id("main-scroll").flex_1().min_w(px(0.0)).h_full().bg(p.canvas).px(px(app.layout.main_pad_x)).overflow_y_scroll()
            .child(render_topbar(p, app.session.locale))
            .when_some(extra_spec, |el, snap| el.child(div().mb(px(14.0)).child(render_spectrum_canvas(snap, 48, p))))
            .children(content).into_any_element()
    } else {
        render_subpage_stage(app, p, cx)
    };
    div().relative().flex_1().min_h(px(0.0)).w_full().flex().flex_col()
        .children(top_b)
        .child(div().flex_1().min_h(px(0.0)).w_full().flex().flex_row().children(left_d).child(center).children(right_d))
        .children(bot_b).children(overlays).into_any_element()
}

fn render_node(
    app: &OrbisApp,
    node: &LayoutNode,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    depth: usize,
    budget: &mut LayoutBudget,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    if depth > MAX_LAYOUT_DEPTH || budget.nodes == 0 {
        return None;
    }
    budget.nodes -= 1;
    match node {
        LayoutNode::Slot { id, slot, visible } if *visible => render_slot(app, id, slot, p, live_meter, budget, cx),
        LayoutNode::Dock { side, size_px, visible: true, child, .. } => {
            let inner = render_node(app, child, p, live_meter, depth + 1, budget, cx)?;
            if matches!(child.as_ref(), LayoutNode::Slot { slot: SlotKind::Sidebar, .. }) { return Some(inner); }
            let safe_sz = if size_px.is_finite() { size_px.clamp(40.0, 900.0) } else { 240.0 };
            let clamped_w = safe_sz.min((app.layout.win_w * 0.38).max(180.0));
            let box_el = match side {
                DockSide::Left | DockSide::Right => div().w(px(clamped_w)).h_full().flex_shrink_0().child(inner),
                DockSide::Top | DockSide::Bottom => div().h(px(safe_sz)).w_full().flex_shrink_0().child(inner),
            };
            Some(box_el.into_any_element())
        }
        LayoutNode::Overlay { id, visible: true, child } => {
            let inner = render_node(app, child, p, live_meter, depth + 1, budget, cx)?;
            let max_w = (app.layout.win_w - 48.0).clamp(240.0, 360.0);
            Some(
                div().id(SharedString::from(format!("deck-ov-{id}"))).absolute().bottom(px(96.0)).right(px(24.0))
                    .max_w(px(max_w)).rounded(px(12.0)).bg(p.modal).border_1().border_color(p.edge).shadow_lg().p(px(10.0))
                    .child(inner).into_any_element(),
            )
        }
        LayoutNode::Stack { visible: true, children, .. } => {
            let items: Vec<AnyElement> = children.iter().filter_map(|c| render_node(app, c, p, live_meter, depth + 1, budget, cx)).collect();
            (!items.is_empty()).then(|| div().w_full().min_w(px(0.0)).flex().flex_col().gap(px(14.0)).children(items).into_any_element())
        }
        LayoutNode::Split { direction, ratio, visible: true, children, .. } => {
            let items: Vec<AnyElement> = children.iter().filter_map(|c| render_node(app, c, p, live_meter, depth + 1, budget, cx)).collect();
            if items.is_empty() { return None; }
            let r = if ratio.is_finite() { ratio.clamp(0.15, 0.85) } else { 0.5 };
            match direction {
                SplitDir::Horizontal if items.len() == 2 && app.layout.content_w >= 680.0 => {
                    let mut it = items.into_iter();
                    let (a, b) = (it.next().unwrap(), it.next().unwrap());
                    Some(div().w_full().min_w(px(0.0)).flex().flex_row().gap(px(14.0))
                        .child(div().w(relative(r)).min_w(px(0.0)).child(a))
                        .child(div().flex_1().min_w(px(0.0)).child(b)).into_any_element())
                }
                SplitDir::Horizontal if app.layout.content_w >= 680.0 => {
                    Some(div().w_full().min_w(px(0.0)).flex().flex_row().gap(px(14.0)).children(items).into_any_element())
                }
                SplitDir::Horizontal | SplitDir::Vertical => {
                    Some(div().w_full().min_w(px(0.0)).flex().flex_col().gap(px(14.0)).children(items).into_any_element())
                }
            }
        }
        _ => None,
    }
}

fn render_slot(
    app: &OrbisApp,
    id: &str,
    slot: &SlotKind,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    budget: &mut LayoutBudget,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let (slots, bundle) = (app.session.slots, &app.engine_ui.deck_bundle);
    match slot {
        SlotKind::Sidebar => app.layout.sidebar_pinned().then(|| render_sidebar(app, p, cx)),
        SlotKind::PlayerBar => Some(render_player_bar(app, p, cx)),
        SlotKind::Hero => slots.show_hero.then(|| render_hero(app, p, cx)),
        SlotKind::Shelf => slots.show_shelf.then(|| render_shelf(app, p, cx)),
        SlotKind::UpNext => slots.show_up_next.then(|| render_up_next(app, p, cx)),
        SlotKind::VuRack => {
            let card = match bundle.theme.shader_mode {
                ShaderMode::RetroLcd => render_retro_lcd_strip(app, live_meter, p),
                _ => render_analog_vu_card(&bundle.theme.name, live_meter, p),
            };
            Some(div().id(SharedString::from(format!("slot-vu-{id}"))).w_full().min_w(px(0.0)).mb(px(14.0)).child(card).into_any_element())
        }
        SlotKind::Spectrum => Some(div().id(SharedString::from(format!("slot-sp-{id}"))).w_full().min_w(px(0.0)).mb(px(14.0)).child(render_spectrum_canvas(live_meter.clone(), 48, p)).into_any_element()),
        SlotKind::JsWidget(_) => {
            if budget.js_widgets == 0 { return None; }
            let js = bundle.widget_js.as_deref()?;
            budget.js_widgets -= 1;
            Some(render_sandboxed_widget(app, js, live_meter, p, cx))
        }
        SlotKind::LensDrawer => Some(
            div().id(SharedString::from(format!("slot-lens-{id}"))).w_full().min_w(px(0.0)).mb(px(12.0)).px(px(14.0)).py(px(10.0)).rounded(px(10.0))
                .bg(p.card).border_1().border_color(p.edge).flex().items_center().justify_between().cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(div().text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(app.session.locale, "lens.title")))
                .child(div().text_size(px(11.6)).text_color(p.accent).child(t(app.session.locale, "queue.open_lens")))
                .on_click(cx.listener(|this, _, _, cx| { this.refresh_lens(); this.modal = Some(ModalKind::FacetLens); cx.notify(); }))
                .into_any_element(),
        ),
        SlotKind::Titlebar => None,
    }
}

fn render_subpage_stage(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let base = div().id("main-scroll").flex_1().min_w(px(0.0)).h_full().bg(p.canvas).px(px(app.layout.main_pad_x));
    match &app.nav {
        ActiveNav::Tracks if app.tracks_view.selected_track.is_some() => base.overflow_y_scroll().child(render_tracks_page(app, p, cx)).into_any_element(),
        ActiveNav::Tracks => base.overflow_hidden().flex().flex_col().child(render_tracks_page(app, p, cx)).into_any_element(),
        ActiveNav::Search => base.overflow_hidden().flex().flex_col().child(render_search_page(app, p, cx)).into_any_element(),
        ActiveNav::History => base.overflow_hidden().flex().flex_col().child(render_history_page(app, p, cx)).into_any_element(),
        ActiveNav::Albums if app.selected_album.is_none() => base.overflow_hidden().flex().flex_col().child(render_albums_page(app, p, cx)).into_any_element(),
        ActiveNav::Albums => base.overflow_y_scroll().child(render_albums_page(app, p, cx)).into_any_element(),
        ActiveNav::Artists if app.artists_view.selected_artist.is_none() => base.overflow_hidden().flex().flex_col().child(render_artists_page(app, p, cx)).into_any_element(),
        ActiveNav::Artists => base.overflow_y_scroll().child(render_artists_page(app, p, cx)).into_any_element(),
        ActiveNav::Settings => base.overflow_y_scroll().child(render_settings_page(app, p, cx)).into_any_element(),
        ActiveNav::Genres => base.overflow_y_scroll().child(render_genres_page(app, p, cx)).into_any_element(),
        ActiveNav::Queue => base.overflow_y_scroll().child(render_queue_page(app, p, cx)).into_any_element(),
        ActiveNav::Favorites => base.overflow_y_scroll().child(render_favorites_page(app, p, cx)).into_any_element(),
        ActiveNav::ListenLater => base.overflow_y_scroll().child(render_listen_later_page(app, p, cx)).into_any_element(),
        ActiveNav::Tags => base.overflow_y_scroll().child(crate::user_tags::render_tags_page(app, p, cx)).into_any_element(),
        ActiveNav::Composers => base.overflow_y_scroll().child(crate::composers::render_composers_page(app, p, cx)).into_any_element(),
        ActiveNav::Compositions => base.overflow_y_scroll().child(crate::compositions::render_compositions_page(app, p, cx)).into_any_element(),
        ActiveNav::LiveRadio => base.overflow_y_scroll().child(crate::radio::render_live_radio_page(app, p, cx)).into_any_element(),
        ActiveNav::Playlist(key) => base.overflow_y_scroll().child(render_playlist_page(app, key, p, cx)).into_any_element(),
        ActiveNav::Home => base.into_any_element(),
    }
}
