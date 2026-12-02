//! Shared "⋯" button + dropdown menu look, so every row/header menu renders the same.
use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, Corner, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled,
    anchored, deferred, div, prelude::*, rgb, rgba,
};

const DANGER: u32 = 0xf87171;

/// Round "⋯" trigger. `bordered` for page headers, plain for table rows.
pub(crate) fn ellipsis_btn(id: impl Into<SharedString>, size: f32, bordered: bool, open: bool, p: Palette) -> Stateful<Div> {
    div()
        .id(id.into())
        .size(p.px(size))
        .rounded(p.r(999.0))
        .flex_shrink_0()
        .bg(if open { p.active_glass } else { rgba(0x00000000) })
        .when(bordered, |el| el.border(p.bw()).border_color(if open { p.accent } else { p.edge }))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| if bordered { s.bg(p.active_glass).border_color(p.accent) } else { s.bg(p.active_glass) })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg("ellipsis", 16.0 * p.m.zoom, if open { p.accent } else { p.subtle }))
}

impl OrbisApp {
    pub(crate) fn close_popover_menus(&mut self) {
        self.queue_ui.close_menus();
        self.history_view.close_menus();
        self.listen_later_view.close_menus();
        self.playlist_view.close_menus();
        self.mfy_menu = None;
        self.detail_menu = None;
        self.menu_hot = None;
    }

    pub(crate) fn has_popover_menu(&self) -> bool {
        self.queue_ui.has_open_menu()
            || self.history_view.has_open_menu()
            || self.listen_later_view.has_open_menu()
            || self.playlist_view.has_open_menu()
            || self.mfy_menu.is_some()
            || self.detail_menu.is_some()
    }
}

/// `menu_hot` is `Some` only while a `menu_btn` menu is open: it closes once the pointer has left both the
/// "⋯" and its card. The grace period lets the pointer cross the gap between them.
fn menu_hover(this: &mut OrbisApp, hovered: bool, cx: &mut Context<'_, OrbisApp>) {
    if this.menu_hot.is_none() {
        return;
    }
    this.menu_hot = Some(hovered);
    if hovered {
        return;
    }
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(180)).await;
        this.update(cx, |a, cx| {
            if a.menu_hot == Some(false) && a.has_popover_menu() {
                a.close_popover_menus();
                a.invalidate(Dirty::Pages, cx);
            }
        })
        .ok();
    })
    .detach();
}

/// "⋯" whose menu opens on hover or click and never toggles shut; leaving it and its card, outside click or Esc closes it.
pub(crate) fn menu_btn(
    id: impl Into<SharedString>,
    size: f32,
    bordered: bool,
    open: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
    on_open: impl Fn(&mut OrbisApp) + 'static,
) -> Stateful<Div> {
    let on_open = std::rc::Rc::new(on_open);
    let on_hover = on_open.clone();
    ellipsis_btn(id, size, bordered, open, p)
        .on_hover(cx.listener(move |this, h: &bool, _, cx| {
            if *h && !open {
                on_hover(this);
                this.menu_hot = Some(true);
                this.invalidate(Dirty::Pages, cx);
            } else {
                menu_hover(this, *h, cx);
            }
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_open(this);
            this.menu_hot = Some(true);
            this.invalidate(Dirty::Pages, cx);
        }))
}

/// Dropdown card body; place it with `anchored_menu`. A mouse-down anywhere outside it closes the row/header menus.
pub(crate) fn menu_card(id: impl Into<SharedString>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Stateful<Div> {
    plain_menu_card(id, p, cx).on_hover(cx.listener(|this, h: &bool, _, cx| menu_hover(this, *h, cx)))
}

/// `menu_card` without the `menu_btn` hover-close, for callers that set their own `on_hover` (gpui allows one).
pub(crate) fn plain_menu_card(id: impl Into<SharedString>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Stateful<Div> {
    div()
        .id(id.into())
        .occlude() // hover must not leak through the card to rows/buttons under it
        .w(p.px(240.0))
        .p(p.px(6.0))
        .rounded(p.r(12.0))
        .bg(p.modal)
        .border(p.bw())
        .border_color(p.edge)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            if this.has_popover_menu() {
                this.close_popover_menus();
                this.invalidate(Dirty::Pages, cx);
            }
        }))
}

/// Floats `card` off the enclosing `relative()` box, whose top edge must be the button's top.
/// The pivot is the button's right edge at mid-height, with a half-button + 4px spacer on both
/// sides of the card: below the button by default, and when that overflows the window gpui's
/// anchored flips to the bottom corner so the card hangs just above the button. Flips left/right too.
pub(crate) fn anchored_menu(btn_h: f32, card: Stateful<Div>, p: Palette) -> AnyElement {
    let gap = btn_h / 2.0 + 4.0;
    let column = div().flex().flex_col().items_end().child(div().h(p.px(gap))).child(card).child(div().h(p.px(gap)));
    div().absolute().top(p.px(btn_h / 2.0)).right_0().child(deferred(anchored().anchor(Corner::TopRight).child(column)).with_priority(3)).into_any_element()
}

pub(crate) fn menu_sep(p: Palette) -> AnyElement {
    div().h(p.px(1.0)).my(p.px(3.0)).bg(p.edge).into_any_element()
}

pub(crate) fn menu_item(
    id: impl Into<SharedString>,
    ico: &'static str,
    label: impl Into<SharedString>,
    danger: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<'_, OrbisApp>) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let tone = if danger { rgb(DANGER) } else { p.ink };
    let ico_tone = if danger { rgb(DANGER) } else { p.accent };
    div()
        .id(id.into())
        .w_full()
        .px(p.px(10.0))
        .py(p.px(7.5))
        .rounded(p.r(7.0))
        .flex()
        .items_center()
        .gap(p.px(9.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg(ico, 14.0 * p.m.zoom, ico_tone))
        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(tone).truncate().child(label.into()))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_press(this, cx);
            this.invalidate_each([Dirty::Pages, Dirty::Library, Dirty::Queue, Dirty::Layer(crate::render_counters::LayerKind::Modal)], cx);
        }))
        .into_any_element()
}

/// Album / artist / track page "⋯": opens on click only, since it holds Remove. `extra` items go above Remove.
#[allow(clippy::too_many_arguments)]
pub(crate) fn detail_menu(
    app: &OrbisApp,
    id: &'static str,
    size: f32,
    bordered: bool,
    reveal: std::path::PathBuf,
    rm_label: SharedString,
    rm_ids: std::sync::Arc<[String]>,
    extra: Vec<AnyElement>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let open = app.detail_menu == Some(id);
    let popover = open.then(|| {
        let card = menu_card(SharedString::from(format!("{id}-popover")), p, cx)
            .child(menu_item(
                format!("{id}-finder"),
                "folder",
                crate::i18n::t(loc, "library.show_in_finder"),
                false,
                p,
                move |a, _| {
                    a.detail_menu = None;
                    // `open -R` exits quietly on a missing file (deleted, or on an unplugged drive).
                    if !reveal.exists() {
                        a.toast_error(crate::i18n::t(a.session.locale, "toast.file_missing"));
                        return;
                    }
                    let _ = std::process::Command::new("open").arg("-R").arg(&reveal).spawn();
                },
                cx,
            ))
            .children(extra)
            .child(menu_sep(p))
            .child(menu_item(
                format!("{id}-rm"),
                "trash-2",
                rm_label,
                true,
                p,
                move |a, _| {
                    a.detail_menu = None;
                    a.modal = Some(crate::state::ModalKind::Confirm(crate::state::ConfirmAction::RemoveTracks(rm_ids.to_vec())));
                },
                cx,
            ));
        anchored_menu(size, card, p)
    });
    div()
        .relative()
        .child(ellipsis_btn(id, size, bordered, open, p).when(!open, |el| el.icon_tip(crate::i18n::t(loc, "tip.more"), p)).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.stop_propagation();
                let next = (!open).then_some(id);
                this.close_popover_menus();
                this.detail_menu = next;
                this.invalidate(Dirty::Pages, cx);
            },
        )))
        .when_some(popover, |el, pop| el.child(pop))
        .into_any_element()
}
