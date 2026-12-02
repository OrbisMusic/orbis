mod empty;
mod header;
pub(crate) mod ops;
#[cfg(test)]
mod oracle_tests;
mod row;
pub mod state;

pub use state::ListenLaterViewState;

use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use empty::render_empty_state;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, deferred, div, prelude::*};
use header::{render_listen_later_hero, render_listen_later_toolbar};
use ops::item_query;
use row::render_item_row;
use state::{filter_listen_later, now_unix_secs};

/// Albums and artists whose size is read; the list is the user's own, so this is far above a real one.
const MAX_COUNTED: usize = 200;

pub fn render_listen_later_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let total = app.session.listen_later.len();
    let visible = filter_listen_later(&app.session.listen_later, app.listen_later_view.kind_filter, &app.listen_later_view.filter);
    let shown = visible.len();
    let has_menu = app.listen_later_view.has_open_menu();
    let now_unix = now_unix_secs();
    // Counts and leads of the albums and artists come from the catalog, once per change.
    let queries: Vec<_> = app.session.listen_later.iter().filter_map(item_query).take(MAX_COUNTED).collect();
    after_render(cx, move |pages, cx| queries.into_iter().for_each(|q| pages.want_summary(q, cx)));

    let mut rows = Vec::with_capacity(shown);
    for (idx, item) in visible.iter().enumerate() {
        rows.push(render_item_row(app, idx, item, now_unix, p, cx));
    }

    let backdrop = div().id("later-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.listen_later_view.close_menus();
            this.invalidate(crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::ListenLater)), cx);
        }),
    );

    div()
        .id("listen-later-page")
        .relative()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(render_listen_later_hero(app, total, shown, p, cx))
        .child(render_listen_later_toolbar(app, total, p, cx))
        .when(rows.is_empty(), |el| el.child(render_empty_state(total > 0, app, p, cx)))
        .when(!rows.is_empty(), |el| el.child(div().w_full().flex().flex_col().children(rows)))
        .when(has_menu, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}
