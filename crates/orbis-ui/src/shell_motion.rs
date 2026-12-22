//! `.transition()`: when a mod's new tree changes a property, the element moves there from where it is seen now.

use crate::shell_style::color;
use crate::shell_tree::{each_child, node_id};
use gpui::Rgba;
use orbis_deck::SemanticColors;
use orbis_shell::{AnimProp, AnimSpec, Ease, StyleSpec, UiNodeSpec};
use std::collections::HashMap;

/// Frames go on this long after a transition should have ended, so that its last step is surely painted.
const SETTLE_MS: u64 = 50;

/// A property's value: a number, or red, green, blue and alpha.
type Value = [f32; 4];

pub(crate) struct Tween {
    pub prop: AnimProp,
    from: Value,
    to: Value,
    begin: u64,
    ms: u32,
    delay: u32,
    ease: Ease,
}

impl Tween {
    fn end(&self) -> u64 {
        self.begin + u64::from(self.delay) + u64::from(self.ms)
    }

    /// Its value at `now`; `None` once it has arrived, where the element's own style says it all.
    pub fn at(&self, now: u64) -> Option<Value> {
        if self.from == self.to || now >= self.end() {
            return None;
        }
        let gone = now.saturating_sub(self.begin + u64::from(self.delay));
        let part = self.ease.at(gone as f32 / self.ms.max(1) as f32);
        let (mut from, mut to) = (self.from, self.to);
        // A colour that comes out of nothing, or goes, keeps its own tint on the way instead of passing through black.
        if matches!(self.prop, AnimProp::Bg | AnimProp::TextColor | AnimProp::BorderColor) {
            if from[3] <= 0.0 {
                from = [to[0], to[1], to[2], 0.0];
            } else if to[3] <= 0.0 {
                to = [from[0], from[1], from[2], 0.0];
            }
        }
        Some(std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part))
    }
}

/// The transitions of one mounted mod, by element id.
#[derive(Default)]
pub(crate) struct Motion {
    tweens: HashMap<String, Vec<Tween>>,
    until: u64,
}

impl Motion {
    /// Takes over the values of `tree`, which has just come for the mod at `key`.
    pub fn follow(&mut self, key: &str, tree: &UiNodeSpec, colors: &SemanticColors, now: u64) {
        let mut old = std::mem::take(&mut self.tweens);
        self.walk(tree, key, &mut String::from("0"), colors, now, &mut old);
    }

    pub fn of(&self, id: &str) -> &[Tween] {
        self.tweens.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn is_moving(&self, now: u64) -> bool {
        now < self.until
    }

    fn walk(&mut self, node: &UiNodeSpec, key: &str, path: &mut String, colors: &SemanticColors, now: u64, old: &mut HashMap<String, Vec<Tween>>) {
        if node.anims.iter().any(|a| matches!(a, AnimSpec::Transition { .. })) {
            let id = node_id(key, node, path);
            let before = old.remove(&id).unwrap_or_default();
            let tweens: Vec<Tween> = node.anims.iter().filter_map(|a| retarget(a, &node.style, &before, colors, now)).collect();
            for t in tweens.iter().filter(|t| t.from != t.to) {
                self.until = self.until.max(t.end() + SETTLE_MS);
            }
            self.tweens.insert(id, tweens);
        }
        each_child(node, path, |child, path| self.walk(child, key, path, colors, now, old));
    }
}

/// The tween `anim` asks for now that its element has `style`; `before` are the element's tweens so far.
fn retarget(anim: &AnimSpec, style: &StyleSpec, before: &[Tween], colors: &SemanticColors, now: u64) -> Option<Tween> {
    let AnimSpec::Transition { prop, duration_ms, ease, delay_ms, from } = *anim else { return None };
    let to = value(style, prop, colors)?;
    let same = before.iter().find(|t| t.prop == prop);
    let (from, begin) = match same {
        // Not a new goal: go on.
        Some(t) if t.to == to => (t.from, t.begin),
        Some(t) => (t.at(now).unwrap_or(t.to), now),
        // It has just appeared.
        None => (from.map_or(to, |v| [v, 0.0, 0.0, 0.0]), now),
    };
    Some(Tween { prop, from, to, begin, ms: duration_ms, delay: delay_ms, ease })
}

/// What `style` says of `prop`; `None` when it says nothing that could be moved.
fn value(style: &StyleSpec, prop: AnimProp, colors: &SemanticColors) -> Option<Value> {
    let number = |v: Option<f32>| v.map(|v| [v, 0.0, 0.0, 0.0]);
    let tint = |v: &Option<String>| v.as_deref().and_then(|v| color(v, colors)).map(|Rgba { r, g, b, a }| [r, g, b, a]);
    match prop {
        AnimProp::Opacity => number(Some(style.opacity.unwrap_or(1.0))),
        AnimProp::Width => number(style.w),
        AnimProp::Height => number(style.h),
        AnimProp::Left => number(style.left),
        AnimProp::Top => number(style.top),
        AnimProp::Rotation => number(Some(style.rotate.unwrap_or(0.0))),
        AnimProp::Scale => number(Some(style.scale.unwrap_or(1.0))),
        AnimProp::Bg => Some(tint(&style.bg).unwrap_or_default()),
        AnimProp::TextColor => tint(&style.text_color),
        AnimProp::BorderColor => tint(&style.border_color),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orbis_shell::UiNodeKind;

    fn node(left: f32) -> UiNodeSpec {
        let mut n = UiNodeSpec::new(UiNodeKind::Div);
        n.style.left = Some(left);
        n.anims = vec![AnimSpec::Transition { prop: AnimProp::Left, duration_ms: 100, ease: Ease::Linear, delay_ms: 0, from: None }];
        n
    }

    #[test]
    fn a_new_goal_is_reached_from_where_the_element_is_seen() {
        let (mut m, colors) = (Motion::default(), SemanticColors::default());
        let left = |m: &Motion, now| m.of("k/0")[0].at(now).map(|v| v[0]);
        m.follow("k", &node(10.0), &colors, 0);
        assert!(!m.is_moving(1) && left(&m, 1).is_none(), "an element appears in place");
        m.follow("k", &node(20.0), &colors, 1000);
        assert_eq!(left(&m, 1050), Some(15.0));
        // The same tree again does not start it over; another goal takes it from half way.
        m.follow("k", &node(20.0), &colors, 1050);
        assert_eq!(left(&m, 1075), Some(17.5));
        m.follow("k", &node(0.0), &colors, 1050);
        assert_eq!(left(&m, 1100), Some(7.5));
        assert!(m.is_moving(1150) && left(&m, 1150).is_none());
        assert!(!m.is_moving(1201));
        m.follow("k", &UiNodeSpec::new(UiNodeKind::Div), &colors, 2000);
        assert!(m.of("k/0").is_empty());
    }
}
