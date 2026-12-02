//! Smart playlists: a playlist whose tracks come from rules (rating, plays, genre, ...) instead of hand-picking.
//! The rules live on `Playlist::smart`; `songs` is re-derived from them whenever the playlist is opened or played.

pub mod logic;

use crate::actions::next_playlist_key;
use crate::assets::icon_svg;
use crate::history::state::now_unix_secs;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, rgb, rgba,
};
use logic::{FIELDS, ICONS, PRESETS, SORTS, SWATCHES, SmartCtx, cond, cond_at, field_key, group_at, op_key, ops_for, preset_rules, sort_key, takes_value};
use orbis_types::{Playlist, Rule, RuleField, RuleGroup, RuleOp, SmartRules};
use std::rc::Rc;

/// Locale keys the editor uses besides the field / op / sort / preset tables (checked by a test).
#[cfg(test)]
pub(crate) const UI_KEYS: [&str; 16] = [
    "smart.title",
    "smart.badge",
    "smart.name_placeholder",
    "smart.presets",
    "smart.matches",
    "smart.match_all",
    "smart.match_any",
    "smart.add_condition",
    "smart.add_group",
    "smart.limit_to",
    "smart.sorted_by",
    "smart.limit_hint",
    "smart.n_match",
    "smart.create",
    "smart.edit_rules",
    "smart.toast_saved",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    Name,
    Limit,
    /// A condition's value, by its path in the rule tree.
    Value(Vec<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartEditor {
    /// The playlist being edited; `None` creates a new one.
    pub key: Option<String>,
    pub name: String,
    pub rules: SmartRules,
    pub limit: String,
    pub focus: Focus,
    pub open_select: Option<String>,
}

impl SmartEditor {
    pub fn active_buf_mut(&mut self) -> &mut String {
        match self.focus.clone() {
            Focus::Limit => &mut self.limit,
            Focus::Value(path) if cond_at(&mut self.rules.root, &path).is_some() => &mut cond_at(&mut self.rules.root, &path).expect("checked above").value,
            _ => &mut self.name,
        }
    }
}

impl OrbisApp {
    fn smart_ctx(&self) -> SmartCtx<'_> {
        SmartCtx::new(
            &self.tracks,
            &self.session.liked,
            &self.session.ratings,
            &self.session.play_counts,
            &self.session.play_history,
            &self.album_dates,
            now_unix_secs(),
        )
    }

    pub(crate) fn smart_editor_mut(&mut self) -> Option<&mut SmartEditor> {
        match &mut self.modal {
            Some(ModalKind::SmartPlaylist(ed)) => Some(ed),
            _ => None,
        }
    }

    pub fn open_smart_editor(&mut self, key: Option<String>) {
        self.close_popover_menus();
        let existing = key.as_ref().and_then(|k| self.session.playlists.iter().find(|p| &p.key == k));
        let (name, rules) = match existing {
            Some(pl) => (pl.name.clone(), pl.smart.clone().unwrap_or_default()),
            None => {
                (String::new(), SmartRules { root: RuleGroup { any: false, rules: vec![cond(RuleField::Rating, RuleOp::AtLeast, "4")] }, ..Default::default() })
            }
        };
        let limit = rules.limit.map(|n| n.to_string()).unwrap_or_default();
        let key = existing.map(|pl| pl.key.clone());
        self.modal = Some(ModalKind::SmartPlaylist(Box::new(SmartEditor { key, name, rules, limit, focus: Focus::Name, open_select: None })));
    }

    pub fn save_smart_playlist(&mut self) {
        let Some(ed) = self.smart_editor_mut().map(|ed| ed.clone()) else { return };
        let loc = self.session.locale;
        let name = match ed.name.trim() {
            "" => t(loc, "smart.title").to_string(),
            n => n.to_string(),
        };
        let mut rules = ed.rules;
        rules.limit = ed.limit.trim().parse::<u32>().ok().filter(|n| *n > 0);
        let songs = self.smart_ctx().evaluate(&rules);
        let key = match ed.key.and_then(|k| self.session.playlists.iter_mut().find(|p| p.key == k)) {
            Some(pl) => {
                if self.session.source == pl.name {
                    self.session.source = name.clone();
                }
                (pl.name, pl.songs, pl.smart) = (name, songs, Some(rules));
                pl.key.clone()
            }
            None => {
                let key = next_playlist_key(&self.session.playlists);
                self.session.playlists.push(Playlist { key: key.clone(), name, songs, smart: Some(rules) });
                key
            }
        };
        self.mark_persist_dirty();
        self.close_modal();
        self.open_playlist(key);
        self.toast_success(t(loc, "smart.toast_saved"));
    }

    /// Re-derives a smart playlist's tracks from its rules (no-op for a plain playlist).
    // shortcut: runs on open / play / enqueue only, so an open page does not follow a rating or play made on it; refresh on tracks_rev / history changes if that matters.
    pub fn refresh_smart_playlist(&mut self, key: &str) {
        let Some(rules) = self.session.playlists.iter().find(|p| p.key == key).and_then(|p| p.smart.clone()) else { return };
        let songs = self.smart_ctx().evaluate(&rules);
        if let Some(pl) = self.session.playlists.iter_mut().find(|p| p.key == key)
            && pl.songs != songs
        {
            pl.songs = songs;
            self.mark_persist_dirty();
        }
    }
}

fn edit(f: impl Fn(&mut SmartEditor) + 'static, cx: &mut Context<OrbisApp>) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        if let Some(ed) = this.smart_editor_mut() {
            f(ed);
        }
        cx.notify();
    })
}

pub fn swatch(color: u8) -> u32 {
    SWATCHES[usize::from(color) % SWATCHES.len()]
}
pub fn icon(idx: u8) -> &'static str {
    ICONS[usize::from(idx) % ICONS.len()]
}

/// Rounded tile with the playlist's icon on a tint of its color (sidebar, editor).
pub fn smart_tile(rules: &SmartRules, size: f32, p: Palette) -> Div {
    let c = swatch(rules.color);
    div()
        .size(p.px(size))
        .flex_shrink_0()
        .rounded(p.r(size * 0.25))
        .bg(rgba((c << 8) | 0x2e))
        .border(p.bw())
        .border_color(rgba((c << 8) | 0x55))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg(icon(rules.icon), size * 0.55 * p.m.zoom, rgb(c)))
}

type Pick = Rc<dyn Fn(&mut SmartEditor)>;

/// Dropdown: the trigger shows `label`, clicking it lists `opts` (label, selected, apply).
fn select(
    id: String,
    label: &'static str,
    w: Option<f32>,
    opts: Vec<(&'static str, bool, Pick)>,
    ed: &SmartEditor,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let open = ed.open_select.as_deref() == Some(id.as_str());
    let toggle_id = id.clone();
    let trigger = div()
        .id(SharedString::from(id.clone()))
        .h(p.px(32.0))
        .px(p.px(10.0))
        .rounded(p.r(7.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if open { p.accent } else { p.edge })
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
        .child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
        .on_click(edit(move |ed| ed.open_select = (ed.open_select.as_deref() != Some(toggle_id.as_str())).then(|| toggle_id.clone()), cx));
    let wrap = div().relative().min_w(p.px(0.0)).when_some(w, |el, w| el.w(p.px(w)).flex_shrink_0()).when(w.is_none(), |el| el.flex_1());
    wrap.child(trigger)
        .when(open, |el| {
            let items = opts
                .into_iter()
                .enumerate()
                .map(|(i, (lbl, on, pick))| {
                    let close = Rc::new(move |ed: &mut SmartEditor| {
                        pick(ed);
                        ed.open_select = None;
                    });
                    div()
                        .id(SharedString::from(format!("{id}-opt-{i}")))
                        .w_full()
                        .px(p.px(10.0))
                        .py(p.px(7.0))
                        .rounded(p.r(7.0))
                        .flex()
                        .items_center()
                        .gap(p.px(9.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(div().size(p.px(14.0)).flex_shrink_0().when(on, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent))))
                        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(if on { p.accent } else { p.ink }).truncate().child(lbl))
                        .on_click(edit(move |ed| close(ed), cx))
                })
                .collect::<Vec<_>>();
            let card = crate::popover_menu::plain_menu_card(SharedString::from(format!("{id}-menu")), p, cx).w(p.px(220.0)).children(items);
            el.child(crate::popover_menu::anchored_menu(32.0, card, p))
        })
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn input(id: String, value: &str, placeholder: &str, active: bool, focus: Focus, h: f32, p: Palette, cx: &mut Context<OrbisApp>) -> gpui::Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .h(p.px(h))
        .px(p.px(10.0))
        .rounded(p.r(7.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .overflow_hidden()
        .cursor_text()
        .text_size(p.text(12.8))
        .child(crate::text_field::field_text(value, placeholder, active, 15.0, p))
        .on_click(edit(move |ed| ed.focus = focus.clone(), cx))
}

fn link(id: String, ico: &'static str, label: &'static str, p: Palette, f: impl Fn(&mut SmartEditor) + 'static, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .text_size(p.text(12.0))
        .text_color(p.subtle)
        .hover(|s| s.text_color(p.ink))
        .child(icon_svg(ico, 12.0 * p.m.zoom, p.subtle))
        .child(label)
        .on_click(edit(f, cx))
        .into_any_element()
}

fn x_btn(id: String, p: Palette, f: impl Fn(&mut SmartEditor) + 'static, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .size(p.px(26.0))
        .flex_shrink_0()
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg("x", 13.0 * p.m.zoom, p.subtle))
        .on_click(edit(f, cx))
        .into_any_element()
}

fn remove_rule(ed: &mut SmartEditor, path: &[usize]) {
    let Some((&last, parent)) = path.split_last() else { return };
    if let Some(g) = group_at(&mut ed.rules.root, parent)
        && last < g.rules.len()
    {
        g.rules.remove(last);
    }
    ed.focus = Focus::Name;
}

fn add_condition(ed: &mut SmartEditor, group: &[usize]) {
    if let Some(g) = group_at(&mut ed.rules.root, group) {
        g.rules.push(cond(RuleField::Title, RuleOp::Contains, ""));
        ed.focus = Focus::Value([group, &[g.rules.len() - 1]].concat());
    }
}

fn match_select(id: String, any: bool, group: Vec<usize>, ed: &SmartEditor, loc: orbis_types::LocaleId, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let opts = [(false, "smart.match_all"), (true, "smart.match_any")]
        .into_iter()
        .map(|(v, k)| {
            let g = group.clone();
            let pick: Pick = Rc::new(move |ed| {
                if let Some(g) = group_at(&mut ed.rules.root, &g) {
                    g.any = v;
                }
            });
            (t(loc, k), v == any, pick)
        })
        .collect();
    select(id, t(loc, if any { "smart.match_any" } else { "smart.match_all" }), Some(160.0), opts, ed, p, cx)
}

fn cond_row(c: &orbis_types::Condition, path: Vec<usize>, ed: &SmartEditor, loc: orbis_types::LocaleId, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let pid = path.iter().map(usize::to_string).collect::<Vec<_>>().join("-");
    let field_opts = FIELDS
        .iter()
        .map(|&f| {
            let path = path.clone();
            let pick: Pick = Rc::new(move |ed| {
                if let Some(c) = cond_at(&mut ed.rules.root, &path)
                    && c.field != f
                {
                    c.field = f;
                    if !ops_for(f).contains(&c.op) {
                        c.op = ops_for(f)[0];
                        c.value.clear();
                    }
                }
            });
            (t(loc, field_key(f)), f == c.field, pick)
        })
        .collect();
    let op_opts = ops_for(c.field)
        .iter()
        .map(|&o| {
            let path = path.clone();
            let pick: Pick = Rc::new(move |ed| {
                if let Some(c) = cond_at(&mut ed.rules.root, &path) {
                    c.op = o;
                }
            });
            (t(loc, op_key(o)), o == c.op, pick)
        })
        .collect();
    let focus = Focus::Value(path.clone());
    let active = ed.focus == focus;
    let rm = path.clone();
    div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(select(format!("smart-f-{pid}"), t(loc, field_key(c.field)), None, field_opts, ed, p, cx))
        .child(select(format!("smart-o-{pid}"), t(loc, op_key(c.op)), Some(150.0), op_opts, ed, p, cx))
        .child(if takes_value(c.field) {
            input(format!("smart-v-{pid}"), &c.value, "", active, focus, 32.0, p, cx).w(p.px(150.0)).flex_shrink_0().into_any_element()
        } else {
            div().w(p.px(150.0)).flex_shrink_0().into_any_element()
        })
        .child(x_btn(format!("smart-x-{pid}"), p, move |ed| remove_rule(ed, &rm), cx))
        .into_any_element()
}

fn section_label(text: &'static str, p: Palette) -> Div {
    div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(text.to_uppercase())
}

fn divider(p: Palette) -> Div {
    div().h(p.px(1.0)).w_full().bg(p.edge)
}

pub fn render_smart_body(app: &OrbisApp, ed: &SmartEditor, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let ctx = app.smart_ctx();
    // shortcut: re-counts the whole library each render while the editor is open; cache by (rules, tracks_rev) if libraries get huge.
    let n_match = ctx.matching(&ed.rules.root).len();
    let rules = &ed.rules;

    let swatches = (0..SWATCHES.len() as u8)
        .map(|i| {
            let on = rules.color == i;
            div()
                .id(SharedString::from(format!("smart-c-{i}")))
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |el| el.border_2().border_color(rgb(swatch(i))))
                .child(div().size(p.px(if on { 16.0 } else { 20.0 })).rounded(p.r(999.0)).bg(rgb(swatch(i))))
                .on_click(edit(move |ed| ed.rules.color = i, cx))
        })
        .collect::<Vec<_>>();
    let icons = (0..ICONS.len() as u8)
        .map(|i| {
            let on = rules.icon == i;
            div()
                .id(SharedString::from(format!("smart-i-{i}")))
                .size(p.px(28.0))
                .rounded(p.r(7.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(icon(i), 14.0 * p.m.zoom, if on { p.ink } else { p.subtle }))
                .on_click(edit(move |ed| ed.rules.icon = i, cx))
        })
        .collect::<Vec<_>>();
    let presets = PRESETS
        .iter()
        .map(|&(id, key, ico, color)| {
            let rules = preset_rules(id, &ctx);
            let label = t(loc, key);
            div()
                .id(SharedString::from(format!("smart-p-{id}")))
                .h(p.px(30.0))
                .px(p.px(10.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg(icon(ico), 12.5 * p.m.zoom, rgb(swatch(color))))
                .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
                .on_click(edit(
                    move |ed| {
                        ed.limit = rules.limit.map(|n| n.to_string()).unwrap_or_default();
                        ed.rules = rules.clone();
                        if ed.name.trim().is_empty() {
                            ed.name = label.to_string();
                        }
                        ed.focus = Focus::Name;
                    },
                    cx,
                ))
        })
        .collect::<Vec<_>>();

    let mut rule_rows: Vec<AnyElement> = Vec::new();
    for (i, r) in rules.root.rules.iter().enumerate() {
        match r {
            Rule::Cond(c) => rule_rows.push(cond_row(c, vec![i], ed, loc, p, cx)),
            Rule::Group(g) => {
                let inner = g
                    .rules
                    .iter()
                    .enumerate()
                    .filter_map(|(j, r)| match r {
                        Rule::Cond(c) => Some(cond_row(c, vec![i, j], ed, loc, p, cx)),
                        Rule::Group(_) => None,
                    })
                    .collect::<Vec<_>>();
                rule_rows.push(
                    div()
                        .p(p.px(10.0))
                        .rounded(p.r(9.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .flex_col()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .child(match_select(format!("smart-m-{i}"), g.any, vec![i], ed, loc, p, cx))
                                .child(div().flex_1())
                                .child(x_btn(format!("smart-gx-{i}"), p, move |ed| remove_rule(ed, &[i]), cx)),
                        )
                        .children(inner)
                        .child(link(format!("smart-gadd-{i}"), "plus", t(loc, "smart.add_condition"), p, move |ed| add_condition(ed, &[i]), cx))
                        .into_any_element(),
                );
            }
        }
    }

    let sort_opts = SORTS
        .iter()
        .map(|&s| {
            let pick: Pick = Rc::new(move |ed| ed.rules.sort = s);
            (t(loc, sort_key(s)), s == rules.sort, pick)
        })
        .collect();
    let pill = |id: &'static str| {
        div()
            .id(id)
            .h(p.px(34.0))
            .px(p.px(16.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(p.text(12.8))
    };
    let editing = ed.key.is_some();

    let body = div()
        .id("smart-editor")
        .flex()
        .flex_col()
        .gap(p.px(16.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if let Some(ed) = this.smart_editor_mut()
                    && ed.open_select.take().is_some()
                {
                    cx.notify();
                }
            }),
        )
        .child(
            div().flex().items_center().gap(p.px(10.0)).child(smart_tile(rules, 40.0, p)).child(
                input("smart-name".into(), &ed.name, t(loc, "smart.name_placeholder"), ed.focus == Focus::Name, Focus::Name, 40.0, p, cx)
                    .flex_1()
                    .text_size(p.text(14.0)),
            ),
        )
        .child(div().flex().flex_wrap().items_center().gap(p.px(4.0)).children(swatches))
        .child(div().flex().flex_wrap().items_center().gap(p.px(4.0)).children(icons))
        .child(divider(p))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(section_label(t(loc, "smart.presets"), p))
                .child(div().flex().flex_wrap().gap(p.px(8.0)).children(presets)),
        )
        .child(divider(p))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child(t(loc, "smart.matches")))
                        .child(match_select("smart-m-root".into(), rules.root.any, Vec::new(), ed, loc, p, cx)),
                )
                .children(rule_rows)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(16.0))
                        .child(link("smart-add".into(), "plus", t(loc, "smart.add_condition"), p, |ed| add_condition(ed, &[]), cx))
                        .child(link(
                            "smart-add-g".into(),
                            "layers",
                            t(loc, "smart.add_group"),
                            p,
                            |ed| {
                                ed.rules.root.rules.push(Rule::Group(RuleGroup { any: true, rules: vec![cond(RuleField::Title, RuleOp::Contains, "")] }));
                                ed.focus = Focus::Value(vec![ed.rules.root.rules.len() - 1, 0]);
                            },
                            cx,
                        )),
                ),
        )
        .child(divider(p))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .text_size(p.text(12.8))
                        .text_color(p.subtle)
                        .child(t(loc, "smart.limit_to"))
                        .child(input("smart-limit".into(), &ed.limit, "—", ed.focus == Focus::Limit, Focus::Limit, 32.0, p, cx).w(p.px(80.0)))
                        .child(t(loc, "smart.sorted_by"))
                        .child(select("smart-sort".into(), t(loc, sort_key(rules.sort)), Some(170.0), sort_opts, ed, p, cx)),
                )
                .child(div().text_size(p.text(11.4)).text_color(p.muted).child(t(loc, "smart.limit_hint"))),
        )
        .child(divider(p))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().flex_1().text_size(p.text(12.8)).text_color(p.subtle).child(tf(loc, "smart.n_match", &[("n", &n_match.to_string())])))
                .child(pill("smart-cancel").text_color(p.ink).hover(|s| s.bg(p.active_bg)).child(t(loc, "common.cancel")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.close_modal();
                        cx.notify();
                    },
                )))
                .child(
                    pill("smart-save")
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .hover(|s| s.opacity(0.9))
                        .child(t(loc, if editing { "settings.ai_save" } else { "smart.create" }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_smart_playlist();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element();
    (t(loc, "smart.title").into(), body)
}
