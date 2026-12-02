use super::logic::{FIELDS, cond, cond_at, field_key, group_at, op_key, ops_for, takes_value};
use super::widgets::{Pick, input, link, select, x_btn};
use super::{Focus, SmartEditor};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};
use orbis_types::{Condition, LocaleId, Rule, RuleField, RuleGroup, RuleOp};
use std::rc::Rc;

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

fn match_select(
    id: String,
    any: bool,
    group: Vec<usize>,
    ed: &SmartEditor,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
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

fn cond_row(c: &Condition, path: Vec<usize>, ed: &SmartEditor, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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

pub(super) fn render_rules_section(ed: &SmartEditor, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let rules = &ed.rules;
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
        )
        .into_any_element()
}
