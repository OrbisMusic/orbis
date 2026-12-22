//! Materializes `orbis-shell` `UiNodeSpec` trees into native GPUI elements.

use crate::cover::{Fit, Look, Turn, render_cover_image, render_drawing, render_mod_cover};
use crate::mini_player::cone_push;
use crate::native_slots::{render_native_slot, render_waveform};
use crate::peq_canvas::render_peq_canvas;
use crate::shell_canvas::{self, Beat};
use crate::shell_input::render_input;
use crate::shell_motion::Motion;
use crate::shell_state::Capture;
use crate::shell_style::{Moved, apply_anims, corners};
use crate::shell_tree::{Drawn, Kept};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::vu_spectrum_canvas::{render_analog_vu_card, render_retro_lcd_strip, render_spectrum_canvas};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Corners, FontWeight, InteractiveElement, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, ScrollWheelEvent, SharedString, Stateful, StatefulInteractiveElement, Styled, Transformation, Window, div,
    point, px, radians, size, svg,
};
use orbis_shell::{EventSpec, ScrollTo, ShellRequest, UiNodeKind, UiNodeSpec};
use orbis_types::MeterTapSnapshot;
use serde_json::{Value, json};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

/// Shared inputs for materializing one mounted mod tree.
pub(crate) struct MatCtx<'a> {
    pub app: &'a OrbisApp,
    pub p: Palette,
    pub key: &'a str,
    meter: &'a MeterTapSnapshot,
    beat: Rc<Beat>,
    motion: Option<&'a Motion>,
}

impl OrbisApp {
    /// Where the music and the animation clock stand in this frame.
    fn beat(&self, meter: &MeterTapSnapshot) -> Beat {
        let duration = self.current_track().map_or(0.0, |t| t.duration);
        let position = if duration > 0.0 { (self.session.elapsed / duration) as f32 } else { 0.0 };
        let still = Beat { ms: self.shell.elapsed_ms(), channels: [0.0; 2], speakers: [0.0; 2], spectrum: Vec::new(), position };
        if !self.is_playing() {
            return still;
        }
        let now = [meter.peak_linear, cone_push(meter.peak_linear, &meter.spectrum_64)];
        let [channels, speakers] = self.shell.fall_back(now, Instant::now());
        Beat { channels, speakers, spectrum: meter.spectrum_64.clone(), ..still }
    }
}

/// The last tree of the mod mounted at `key`; its events go to the mod VMs on the `orbis-shell` thread.
pub(crate) fn render_mod(app: &OrbisApp, p: Palette, meter: &MeterTapSnapshot, key: &str, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let shell = &app.shell;
    let tree = shell.trees.get(key)?;
    let drawn = shell.drawn.get(key, tree, &shell.workspace.theme.colors, &app.engine_ui.theme_metrics.mono_font, p);
    let c = MatCtx { app, p, key, meter, beat: Rc::new(app.beat(meter)), motion: shell.motion.get(key) };
    let focus = key.to_owned();
    let focus = cx.listener(move |this, _: &MouseDownEvent, _, _| this.shell.focused_mod = Some(focus.clone()));
    Some(element(&c, tree, &drawn, cx).on_mouse_down(MouseButton::Left, focus).into_any_element())
}

fn element(c: &MatCtx<'_>, node: &UiNodeSpec, d: &Drawn, cx: &mut Context<'_, OrbisApp>) -> Stateful<gpui::Div> {
    let p = c.p;
    let kept = c.kept(node, d);
    let scroll = kept.as_ref().map(|k| k.scroll.clone());
    let kept = kept.unwrap_or_default();
    let mut base = div();
    if let Some(handler) = node.events.resize {
        base = base.on_children_prepainted(report_size(cx.entity(), c.key.to_owned(), handler, Rc::clone(&kept)));
    }
    let mut el = base.id(d.id.clone());
    *el.style() = d.style.clone();
    if let Some(scroll) = &scroll {
        // Not only to scroll: this is how an element's box is known when an event comes.
        el = el.track_scroll(scroll);
    }
    let tweens = c.motion.map_or(&[][..], |m| m.of(&d.id));
    let Moved { frame, turn } = apply_anims(el.style(), node, tweens, &c.beat, p);
    if let Some(h) = &d.hover {
        el = el.hover(|_| h.clone());
    }
    if let Some(a) = &d.active {
        el = el.active(|_| a.clone());
    }
    if node.style.overflow.as_deref() == Some("scroll") {
        el = el.overflow_scroll();
    }
    el = wire_events(el, &node.events, c, d, &kept, cx);
    let leaf: Option<AnyElement> = match &node.kind {
        UiNodeKind::Div | UiNodeKind::VFlex | UiNodeKind::HFlex => None,
        UiNodeKind::Text { .. } => Some(frame.map_or_else(|| d.text.clone(), SharedString::from).into_any_element()),
        UiNodeKind::Svg { .. } => {
            let ink = el.style().text.as_ref().and_then(|t| t.color).unwrap_or_else(|| p.ink.into());
            let icon = svg().path(d.text.clone()).size_full().text_color(ink);
            let turned = || Transformation::rotate(radians(turn.degrees.to_radians())).with_scaling(size(turn.scale, turn.scale));
            Some(if turn == Turn::default() { icon } else { icon.with_transformation(turned()) }.into_any_element())
        }
        UiNodeKind::Image { path, fit } => {
            let fit = match fit.as_deref() {
                Some("contain") => Fit::Contain,
                Some("fill") => Fit::Fill,
                _ => Fit::Cover,
            };
            render_cover_image(PathBuf::from(path), Look { radii: corners(&node.style, p), fit, turn, ..Look::default() })
        }
        UiNodeKind::Drawing { svg } => Some(render_drawing(d.id.clone(), p.m.zoom, svg, turn)),
        UiNodeKind::Canvas { .. } => d.picture.as_ref().map(|pic| shell_canvas::render(Rc::clone(pic), Rc::clone(&c.beat), p.m.zoom).into_any_element()),
        UiNodeKind::Input { state_id, placeholder, value } => {
            let (next, leaf) = render_input(el, c, state_id, placeholder, value, node.events.key_down, cx);
            el = next;
            Some(leaf)
        }
        UiNodeKind::Button { label } => label.is_some().then(|| div().font_weight(FontWeight::MEDIUM).child(d.text.clone()).into_any_element()),
        UiNodeKind::ScrollArea { axis, scroll_to, .. } => {
            let sideways = axis.as_deref() == Some("x");
            follow_scroll_to(&kept, *scroll_to, sideways, p);
            el = match axis.as_deref() {
                Some("x") => el.overflow_x_scroll(),
                Some("both") => el.overflow_scroll(),
                _ => el.overflow_y_scroll(),
            };
            None
        }
        UiNodeKind::VirtualList { count, item_height, first, scroll_to, .. } => {
            follow_scroll_to(&kept, *scroll_to, false, p);
            let (h, end) = (p.px(*item_height), first + node.children.len());
            if let Some(handler) = node.events.range {
                c.ask_rows(&kept, f32::from(h), *count, *first..end, handler);
            }
            // shortcut: a pixel position is an f32, exact to 1 px up to 16 million px (400,000 rows of 40).
            let blank = |rows: usize| div().h(h * rows as f32).flex_shrink_0();
            let rows: Vec<_> = node.children.iter().zip(&d.children).map(|(n, d)| div().h(h).flex_shrink_0().child(element(c, n, d, cx))).collect();
            return el.overflow_y_scroll().child(blank(*first)).children(rows).child(blank(count.saturating_sub(end)));
        }
        UiNodeKind::NativeSlot { slot } => render_native_slot(c.app, *slot, p, c.meter, cx),
        UiNodeKind::VuMeter { label, style } => Some(match style.as_deref() {
            Some("lcd" | "retro") => render_retro_lcd_strip(c.app, c.meter, p),
            _ => render_analog_vu_card(label.as_deref().unwrap_or("VU"), c.meter, p, c.app.session.locale),
        }),
        UiNodeKind::Spectrum { bins } => Some(render_spectrum_canvas(c.meter.clone(), usize::from(bins.unwrap_or(48).max(4)), p)),
        UiNodeKind::Waveform { .. } => Some(render_waveform(c.app, p, cx)),
        UiNodeKind::CoverArt { track_id, radius } => {
            let track = match track_id {
                Some(id) => c.app.track_by_id(id),
                None => c.app.current_track(),
            };
            Some(render_mod_cover(track, Look { radii: Corners::all(p.r(radius.unwrap_or(8.0))), turn, ..Look::default() }))
        }
        UiNodeKind::PeqCanvas { .. } => Some(render_peq_canvas(&c.app.session.dsp.bands, c.app.engine_ui.peq_selected_band, c.app.audio.device_rate, p, cx)),
        UiNodeKind::ErrorCard { title, detail } => Some(render_error_card(title, detail, p)),
    };
    let children: Vec<_> = node.children.iter().zip(&d.children).map(|(n, d)| element(c, n, d, cx)).collect();
    el.children(leaf).children(children)
}

impl MatCtx<'_> {
    /// What is remembered of `node`; most elements need nothing remembered.
    fn kept(&self, node: &UiNodeSpec, d: &Drawn) -> Option<Rc<Kept>> {
        let ev = &node.events;
        let pointer = [ev.click, ev.mouse_down, ev.right_click, ev.mouse_up, ev.mouse_move, ev.drag, ev.resize].iter().any(Option::is_some);
        match &node.kind {
            UiNodeKind::ScrollArea { handle_id: Some(h), .. } | UiNodeKind::VirtualList { handle_id: Some(h), .. } => {
                Some(self.app.shell.drawn.kept(&format!("{}:{h}", self.key).into()))
            }
            UiNodeKind::ScrollArea { .. } | UiNodeKind::VirtualList { .. } => Some(self.app.shell.drawn.kept(&d.id)),
            _ => pointer.then(|| self.app.shell.drawn.kept(&d.id)),
        }
    }

    /// Asks the mod for the rows a list of `count` rows, each `row` px high, needs beyond those it `has`.
    fn ask_rows(&self, kept: &Kept, row: f32, count: usize, has: Range<usize>, handler: u32) {
        let seen = f32::from(kept.scroll.bounds().size.height);
        // Before its first layout a list may be as tall as the window.
        let view = if seen > 0.0 { seen } else { self.app.shell.viewport.1 };
        let want = range_to_ask(-f32::from(kept.scroll.offset().y), view, row, count, has).map(|r| (r.start, r.end));
        if kept.asked.replace(want) != want
            && let Some((first, last)) = want
        {
            self.app.shell.send(ShellRequest::Move { mount_key: self.key.to_owned(), handler, payload: json!({ "first": first, "last": last }) });
        }
    }
}

/// Most rows a mod makes at once (`virtual_list` in the prelude has the same).
const MAX_ROWS: f32 = 240.0;

/// The rows to ask for when a list scrolled down by `top` has less than half a screen left on either side of the view:
/// a whole screen on both, as far as [`MAX_ROWS`] allows. All in px.
fn range_to_ask(top: f32, view: f32, row: f32, count: usize, has: Range<usize>) -> Option<Range<usize>> {
    if row <= 0.0 || view <= 0.0 {
        return None;
    }
    let spare = view.min((MAX_ROWS * row - view) / 2.0 - row).max(0.0);
    let rows = |more: f32| (((top - more) / row).floor().max(0.0) as usize).min(count)..(((top + view + more) / row).ceil().max(0.0) as usize).min(count);
    let need = rows(spare / 2.0);
    let enough = need.is_empty() || (has.start <= need.start && need.end <= has.end);
    (!enough).then(|| rows(spare))
}

/// Carries out `ScrollHandle.scrollTo`, once per call; the layout keeps it within the content.
fn follow_scroll_to(kept: &Kept, goal: Option<ScrollTo>, sideways: bool, p: Palette) {
    if let Some(ScrollTo { n, to }) = goal
        && kept.scrolled.replace(n) != n
    {
        let (at, to) = (kept.scroll.offset(), -p.px(to));
        kept.scroll.set_offset(if sideways { point(to, at.y) } else { point(at.x, to) });
    }
}

/// Tells the mod the element's size when it is not what it was told last.
fn report_size(app: gpui::Entity<OrbisApp>, key: String, handler: u32, kept: Rc<Kept>) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let size = kept.scroll.bounds().size;
        let now = Some((f32::from(size.width), f32::from(size.height)));
        if kept.size.replace(now) == now {
            return;
        }
        let (app, key) = (app.clone(), key.clone());
        // The app is not to be touched while it is being drawn.
        cx.defer(move |cx| {
            app.update(cx, |app, _| {
                let zoom = app.shell.zoom.max(0.1);
                app.shell_dispatch(&key, handler, json!({ "width": f32::from(size.width) / zoom, "height": f32::from(size.height) / zoom }));
            });
        });
    }
}

/// A pointer event as the mod sees it, in the unzoomed points it lays out in.
pub(crate) fn pointer_json(at: Point<Pixels>, m: Modifiers, clicks: usize, zoom: f32) -> Value {
    let zoom = zoom.max(0.1);
    json!({
        "x": f32::from(at.x) / zoom, "y": f32::from(at.y) / zoom, "clicks": clicks,
        "shift": m.shift, "cmd": m.platform, "alt": m.alt, "ctrl": m.control,
    })
}

/// [`pointer_json`], and where that is in the element whose box is `b`.
fn local_json(at: Point<Pixels>, m: Modifiers, clicks: usize, zoom: f32, b: Bounds<Pixels>) -> Value {
    let mut v = pointer_json(at, m, clicks, zoom);
    let zoom = zoom.max(0.1);
    let (x, y) = (at.x - b.origin.x, at.y - b.origin.y);
    for (name, n) in [("localX", x), ("localY", y), ("width", b.size.width), ("height", b.size.height)] {
        v[name] = json!(f32::from(n) / zoom);
    }
    v
}

/// What `on_drag` hears; `phase` is `start`, `move` or `end`, `dx` and `dy` the way from where it started.
pub(crate) fn drag_json(cap: &Capture, phase: &str, at: Point<Pixels>, m: Modifiers, zoom: f32) -> Value {
    let mut v = local_json(at, m, 1, zoom, cap.bounds);
    let zoom = zoom.max(0.1);
    v["phase"] = json!(phase);
    v["dx"] = json!(f32::from(at.x - cap.from.x) / zoom);
    v["dy"] = json!(f32::from(at.y - cap.from.y) / zoom);
    v
}

/// The listeners `ev` asks for. In one element the listener added last hears a press first.
fn wire_events(mut el: Stateful<gpui::Div>, ev: &EventSpec, c: &MatCtx<'_>, d: &Drawn, kept: &Rc<Kept>, cx: &mut Context<'_, OrbisApp>) -> Stateful<gpui::Div> {
    let on = |id: u32| (c.key.to_owned(), id, Rc::clone(kept));
    if ev.window_drag {
        el = el.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, _| {
                if !this.shell.press_taken {
                    this.shell.press_taken = true;
                    this.grab_window(window);
                }
            }),
        );
    }
    if let Some((key, id, kept)) = ev.click.map(on) {
        // Children hear the press first, so a button on a `window_drag` element does not move the window.
        el = el.on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.shell.press_taken = true)).on_click(cx.listener(
            move |this, e: &ClickEvent, _, _| {
                this.shell.pressed_at = Some(Instant::now());
                let at = local_json(e.position(), e.modifiers(), e.click_count(), this.shell.zoom, kept.scroll.bounds());
                this.shell_dispatch(&key, id, at);
            },
        ));
    }
    if let Some((key, id, kept)) = ev.mouse_down.map(on) {
        let listener = cx.listener(move |this, e: &MouseDownEvent, _, _| {
            this.shell.press_taken = true;
            this.shell.pressed_at = Some(Instant::now());
            this.shell_dispatch(&key, id, local_json(e.position, e.modifiers, e.click_count, this.shell.zoom, kept.scroll.bounds()));
        });
        el = el.on_mouse_down(MouseButton::Left, listener);
    }
    if let Some((key, id, kept)) = ev.drag.map(on) {
        let place = d.id.clone();
        let listener = cx.listener(move |this, e: &MouseDownEvent, _, _| {
            if this.shell.press_taken {
                return;
            }
            this.shell.press_taken = true;
            let cap = Capture { place: place.clone(), key: key.clone(), handler: id, bounds: kept.scroll.bounds(), from: e.position };
            this.shell_dispatch(&key, id, drag_json(&cap, "start", e.position, e.modifiers, this.shell.zoom));
            this.shell.capture = Some(cap);
        });
        el = el.on_mouse_down(MouseButton::Left, listener);
    }
    if let Some((key, id, kept)) = ev.right_click.map(on) {
        let listener = cx.listener(move |this, e: &MouseDownEvent, _, _| {
            this.shell_dispatch(&key, id, local_json(e.position, e.modifiers, e.click_count, this.shell.zoom, kept.scroll.bounds()));
        });
        el = el.on_mouse_down(MouseButton::Right, listener);
    }
    if let Some((key, id, kept)) = ev.mouse_up.map(on) {
        let listener = cx.listener(move |this, e: &MouseUpEvent, _, _| {
            this.shell_dispatch(&key, id, local_json(e.position, e.modifiers, e.click_count, this.shell.zoom, kept.scroll.bounds()));
        });
        el = el.on_mouse_up(MouseButton::Left, listener);
    }
    if let Some((mount_key, handler, kept)) = ev.mouse_move.map(on) {
        el = el.on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, _| {
            let payload = local_json(e.position, e.modifiers, 0, this.shell.zoom, kept.scroll.bounds());
            this.shell.send(ShellRequest::Move { mount_key: mount_key.clone(), handler, payload });
        }));
    }
    if let Some((key, id, _)) = ev.hover.map(on) {
        el = el.on_hover(cx.listener(move |this, hovered: &bool, _, _| this.shell_dispatch(&key, id, json!(*hovered))));
    }
    if let Some((key, id, _)) = ev.scroll_wheel.map(on) {
        el = el.on_scroll_wheel(cx.listener(move |this, e: &ScrollWheelEvent, _, _| {
            let d = e.delta.pixel_delta(px(16.0));
            this.shell_dispatch(&key, id, json!({ "deltaX": f32::from(d.x), "deltaY": f32::from(d.y) }));
        }));
    }
    if let Some(words) = &ev.tip {
        el = el.icon_tip(words.clone(), c.p);
    }
    if ev.block_pointer { el.occlude() } else { el }
    // key_down / window_mouse_* / size_change are window-level: see `shell_input`.
}

/// Native isolation card shown when a mod fails or trips its runtime budget.
pub fn render_error_card(title: &str, detail: &str, p: Palette) -> AnyElement {
    div()
        .p(p.px(12.0))
        .rounded(p.r(10.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.danger)
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .child(div().text_size(p.text(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.danger).child(title.to_string()))
        .child(div().text_size(p.text(11.0)).text_color(p.muted).child(detail.to_string()))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::range_to_ask;

    #[test]
    fn a_list_asks_for_rows_before_they_are_seen() {
        let ask = |top, has| range_to_ask(top, 400.0, 40.0, 1000, has);
        assert_eq!(ask(0.0, 0..0), Some(0..20), "a screen of ten and one after it");
        assert_eq!(ask(0.0, 0..20), None);
        assert_eq!(ask(200.0, 0..20), None, "half a screen is still there");
        assert_eq!(ask(240.0, 0..20), Some(0..26));
        assert_eq!(ask(20_000.0, 0..26), Some(490..520));
        assert_eq!(ask(39_600.0, 970..1000), None, "the end");
        assert_eq!(range_to_ask(0.0, 400.0, 40.0, 0, 0..0), None);
        // Rows so low that a screen on each side would be more than a mod makes.
        let low = range_to_ask(4000.0, 1000.0, 5.0, 100_000, 0..0).map_or(0, |r| r.len());
        assert!((200..=240).contains(&low), "{low}");
    }
}
