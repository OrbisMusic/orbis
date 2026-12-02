//! Evaluates smart playlist rules against the library, plus the field/op tables and presets the editor offers.

use orbis_types::{Condition, Rule, RuleField, RuleGroup, RuleOp, SmartRules, SmartSort};

pub const SWATCHES: [u32; 10] = [0x8b5cf6, 0x22c55e, 0x0ea5e9, 0xf59e0b, 0xf43f5e, 0x6366f1, 0xec4899, 0x14b8a6, 0xf97316, 0x84cc16];
pub const ICONS: [&str; 12] = ["music-2", "heart", "star", "sparkles", "moon", "sun", "activity", "headphones", "guitar", "disc-3", "radio", "mic-vocal"];

pub const FIELDS: [RuleField; 14] = [
    RuleField::Title,
    RuleField::Artist,
    RuleField::Album,
    RuleField::Genre,
    RuleField::Format,
    RuleField::Rating,
    RuleField::Plays,
    RuleField::LastPlayed,
    RuleField::Added,
    RuleField::Year,
    RuleField::SampleRate,
    RuleField::BitDepth,
    RuleField::Duration,
    RuleField::Liked,
];
pub const SORTS: [SmartSort; 8] = [
    SmartSort::Natural,
    SmartSort::Title,
    SmartSort::Artist,
    SmartSort::Album,
    SmartSort::Rating,
    SmartSort::MostPlayed,
    SmartSort::LastPlayed,
    SmartSort::Added,
];

/// The ops a field offers; the first is the default when the field is picked.
pub fn ops_for(field: RuleField) -> &'static [RuleOp] {
    use RuleField::*;
    match field {
        Title | Artist | Album | Genre | Format => &[RuleOp::Contains, RuleOp::NotContains, RuleOp::Is, RuleOp::IsNot],
        Rating | Plays | Year | SampleRate | BitDepth | Duration => &[RuleOp::AtLeast, RuleOp::AtMost, RuleOp::Is, RuleOp::IsNot],
        LastPlayed | Added => &[RuleOp::InLast, RuleOp::NotInLast],
        Liked => &[RuleOp::Is, RuleOp::IsNot],
    }
}

pub fn takes_value(field: RuleField) -> bool {
    field != RuleField::Liked
}

pub fn field_key(f: RuleField) -> &'static str {
    use RuleField::*;
    match f {
        Title => "smart.f.title",
        Artist => "smart.f.artist",
        Album => "smart.f.album",
        Genre => "smart.f.genre",
        Format => "smart.f.format",
        Rating => "smart.f.rating",
        Plays => "smart.f.plays",
        LastPlayed => "smart.f.last_played",
        Added => "smart.f.added",
        Year => "smart.f.year",
        SampleRate => "smart.f.sample_rate",
        BitDepth => "smart.f.bit_depth",
        Duration => "smart.f.duration",
        Liked => "smart.f.liked",
    }
}

pub fn op_key(o: RuleOp) -> &'static str {
    match o {
        RuleOp::Contains => "smart.op.contains",
        RuleOp::NotContains => "smart.op.not_contains",
        RuleOp::Is => "smart.op.is",
        RuleOp::IsNot => "smart.op.is_not",
        RuleOp::AtLeast => "smart.op.at_least",
        RuleOp::AtMost => "smart.op.at_most",
        RuleOp::InLast => "smart.op.in_last",
        RuleOp::NotInLast => "smart.op.not_in_last",
    }
}

pub fn sort_key(s: SmartSort) -> &'static str {
    match s {
        SmartSort::Natural => "smart.sort.natural",
        SmartSort::Title => "smart.sort.title",
        SmartSort::Artist => "smart.sort.artist",
        SmartSort::Album => "smart.sort.album",
        SmartSort::Rating => "smart.sort.rating",
        SmartSort::MostPlayed => "smart.sort.most_played",
        SmartSort::LastPlayed => "smart.sort.last_played",
        SmartSort::Added => "smart.sort.added",
    }
}

pub fn cond(field: RuleField, op: RuleOp, value: &str) -> Rule {
    Rule::Cond(Condition { field, op, value: value.into() })
}

/// True when a "last played" rule is somewhere in the tree (the catalog then needs the play history).
pub fn mentions_last_played(g: &RuleGroup) -> bool {
    g.rules.iter().any(|r| match r {
        Rule::Cond(c) => c.field == RuleField::LastPlayed,
        Rule::Group(g) => mentions_last_played(g),
    })
}

/// Presets: (id, label key, icon index, color index).
pub const PRESETS: [(&str, &str, u8, u8); 8] = [
    ("most_played", "smart.p.most_played", 6, 8),
    ("fav_styles", "smart.p.fav_styles", 8, 5),
    ("fav_artists", "smart.p.fav_artists", 1, 4),
    ("top_rated", "smart.p.top_rated", 2, 1),
    ("never_played", "smart.p.never_played", 4, 2),
    ("forgotten", "smart.p.forgotten", 9, 3),
    ("recently_added", "smart.p.recently_added", 3, 7),
    ("high_res", "smart.p.high_res", 7, 0),
];

/// `top` is what the ranked presets (`fav_styles`, `fav_artists`) pick: the values the user listens to most.
pub fn preset_rules(id: &str, top: &[String]) -> SmartRules {
    let (icon, color) = PRESETS.iter().find(|p| p.0 == id).map_or((0, 0), |p| (p.2, p.3));
    let all = |rules: Vec<Rule>| RuleGroup { any: false, rules };
    let (root, sort, limit) = match id {
        "most_played" => (all(vec![cond(RuleField::Plays, RuleOp::AtLeast, "3")]), SmartSort::MostPlayed, Some(50)),
        "fav_styles" => (is_any_of(RuleField::Genre, top), SmartSort::MostPlayed, None),
        "fav_artists" => (is_any_of(RuleField::Artist, top), SmartSort::MostPlayed, None),
        "top_rated" => (all(vec![cond(RuleField::Rating, RuleOp::AtLeast, "4")]), SmartSort::Rating, None),
        "never_played" => (all(vec![cond(RuleField::Plays, RuleOp::AtMost, "0")]), SmartSort::Added, None),
        "forgotten" => {
            (all(vec![cond(RuleField::Plays, RuleOp::AtLeast, "3"), cond(RuleField::LastPlayed, RuleOp::NotInLast, "90")]), SmartSort::MostPlayed, None)
        }
        "recently_added" => (all(vec![cond(RuleField::Added, RuleOp::InLast, "30")]), SmartSort::Added, None),
        _ => (
            RuleGroup { any: true, rules: vec![cond(RuleField::SampleRate, RuleOp::AtLeast, "88.2"), cond(RuleField::BitDepth, RuleOp::AtLeast, "24")] },
            SmartSort::Natural,
            None,
        ),
    };
    SmartRules { color, icon, root, limit, sort }
}

fn is_any_of(field: RuleField, values: &[String]) -> RuleGroup {
    RuleGroup { any: true, rules: values.iter().map(|v| cond(field, RuleOp::Is, v)).collect() }
}

/// The group at `path` (each index picks a nested group among its parent's rules).
pub fn group_at<'g>(root: &'g mut RuleGroup, path: &[usize]) -> Option<&'g mut RuleGroup> {
    let Some((&i, rest)) = path.split_first() else { return Some(root) };
    match root.rules.get_mut(i)? {
        Rule::Group(g) => group_at(g, rest),
        Rule::Cond(_) => None,
    }
}

pub fn cond_at<'g>(root: &'g mut RuleGroup, path: &[usize]) -> Option<&'g mut Condition> {
    let (&last, parent) = path.split_last()?;
    match group_at(root, parent)?.rules.get_mut(last)? {
        Rule::Cond(c) => Some(c),
        Rule::Group(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::t;
    use orbis_types::LocaleId;

    #[test]
    fn ranked_presets_take_the_values_they_are_given() {
        let top = vec!["Jazz".to_string(), "Pop".to_string()];
        assert_eq!(preset_rules("fav_styles", &top).root.rules, [cond(RuleField::Genre, RuleOp::Is, "Jazz"), cond(RuleField::Genre, RuleOp::Is, "Pop")]);
        assert!(preset_rules("fav_artists", &[]).root.rules.is_empty());
        assert_eq!(preset_rules("most_played", &[]).limit, Some(50));
        assert!(mentions_last_played(&preset_rules("forgotten", &[]).root));
        assert!(!mentions_last_played(&preset_rules("top_rated", &[]).root));
    }

    #[test]
    fn paths_reach_nested_rules() {
        let mut root = RuleGroup {
            any: false,
            rules: vec![
                cond(RuleField::Title, RuleOp::Contains, "a"),
                Rule::Group(RuleGroup { any: true, rules: vec![cond(RuleField::Artist, RuleOp::Is, "b")] }),
            ],
        };
        assert_eq!(cond_at(&mut root, &[1, 0]).map(|c| c.value.clone()), Some("b".into()));
        assert!(cond_at(&mut root, &[1]).is_none());
        assert!(group_at(&mut root, &[1]).is_some_and(|g| g.any));
    }

    #[test]
    fn smart_locale_keys_resolve() {
        let mut keys: Vec<&str> = FIELDS.iter().map(|f| field_key(*f)).collect();
        keys.extend(FIELDS.iter().flat_map(|f| ops_for(*f)).map(|o| op_key(*o)));
        keys.extend(SORTS.iter().map(|s| sort_key(*s)));
        keys.extend(PRESETS.iter().map(|p| p.1));
        keys.extend(super::super::UI_KEYS);
        for loc in [LocaleId::En, LocaleId::Vi, LocaleId::Ja] {
            for key in &keys {
                assert_ne!(t(loc, key), *key, "missing locale key {key} for {loc:?}");
            }
        }
    }
}
