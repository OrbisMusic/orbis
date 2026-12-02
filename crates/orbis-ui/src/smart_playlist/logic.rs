//! Evaluates smart playlist rules against the library, plus the field/op tables and presets the editor offers.

use crate::album_logic::AlbumDates;
use orbis_types::{Condition, PlayHistoryEntry, Rule, RuleField, RuleGroup, RuleOp, SmartRules, SmartSort, Track};
use std::collections::{BTreeMap, HashMap, HashSet};

const DAY: u64 = 86_400;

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

/// What the rules can see of the library: listening stats, likes, ratings and import order.
pub struct SmartCtx<'a> {
    tracks: &'a [Track],
    liked: HashSet<&'a str>,
    ratings: &'a BTreeMap<String, u8>,
    plays: &'a BTreeMap<String, u32>,
    /// track id -> last played unix.
    last: HashMap<&'a str, u64>,
    dates: &'a AlbumDates,
    now: u64,
}

impl<'a> SmartCtx<'a> {
    pub fn new(
        tracks: &'a [Track],
        liked: &'a [String],
        ratings: &'a BTreeMap<String, u8>,
        plays: &'a BTreeMap<String, u32>,
        history: &'a [PlayHistoryEntry],
        dates: &'a AlbumDates,
        now: u64,
    ) -> Self {
        let mut last: HashMap<&str, u64> = HashMap::new();
        for h in history.iter().filter(|h| h.played_pct >= orbis_db::COUNTED_PLAY_PCT) {
            let l = last.entry(h.track_id.as_str()).or_default();
            *l = (*l).max(h.played_at_unix);
        }
        Self { tracks, liked: liked.iter().map(String::as_str).collect(), ratings, plays, last, dates, now }
    }

    fn plays(&self, t: &Track) -> u32 {
        self.plays.get(&t.id).copied().unwrap_or(0)
    }
    fn last(&self, t: &Track) -> u64 {
        self.last.get(t.id.as_str()).copied().unwrap_or(0)
    }
    fn stars(&self, t: &Track) -> u8 {
        self.ratings.get(&crate::rating::track_key(&t.id)).copied().unwrap_or(0)
    }
    /// Scan order; a track scanned since launch is not in `dates` yet and is the newest.
    fn added(&self, t: &Track) -> i64 {
        self.dates.get(&t.id).map_or(i64::MAX, |d| d.0)
    }
    /// Unix seconds it joined the library (0 = unknown); one scanned since launch joined just now.
    fn added_unix(&self, t: &Track) -> u64 {
        self.dates.get(&t.id).map_or(self.now, |d| d.2)
    }

    fn number(&self, f: RuleField, t: &Track) -> Option<f64> {
        Some(match f {
            RuleField::Rating => f64::from(self.stars(t)),
            RuleField::Plays => f64::from(self.plays(t)),
            RuleField::Year => f64::from(self.dates.get(&t.id)?.1?),
            RuleField::SampleRate => f64::from(t.sample_rate) / 1000.0,
            RuleField::BitDepth => f64::from(t.bit_depth),
            RuleField::Duration => t.duration / 60.0,
            _ => return None,
        })
    }

    fn cond_matches(&self, c: &Condition, t: &Track) -> bool {
        let v = c.value.trim();
        match c.field {
            RuleField::Title | RuleField::Artist | RuleField::Album | RuleField::Genre | RuleField::Format => {
                let hay = match c.field {
                    RuleField::Title => &t.title,
                    RuleField::Artist => &t.artist,
                    RuleField::Album => &t.album,
                    RuleField::Genre => &t.genre,
                    _ => &t.format,
                }
                .to_lowercase();
                let v = v.to_lowercase();
                match c.op {
                    RuleOp::NotContains => !hay.contains(&v),
                    RuleOp::Is => hay.trim() == v,
                    RuleOp::IsNot => hay.trim() != v,
                    _ => hay.contains(&v),
                }
            }
            RuleField::LastPlayed | RuleField::Added => {
                // An unfinished value leaves the condition out rather than emptying the list mid-typing.
                let Ok(days) = v.parse::<f64>() else { return true };
                let at = if c.field == RuleField::Added { self.added_unix(t) } else { self.last(t) };
                let within = at > 0 && (self.now.saturating_sub(at) as f64) <= days * DAY as f64;
                within == (c.op == RuleOp::InLast)
            }
            RuleField::Liked => self.liked.contains(t.id.as_str()) == (c.op == RuleOp::Is),
            f => {
                let Ok(want) = v.parse::<f64>() else { return true };
                let Some(have) = self.number(f, t) else { return false };
                match c.op {
                    RuleOp::AtMost => have <= want + 1e-9,
                    RuleOp::Is => (have - want).abs() < 1e-6,
                    RuleOp::IsNot => (have - want).abs() >= 1e-6,
                    _ => have >= want - 1e-9,
                }
            }
        }
    }

    fn group_matches(&self, g: &RuleGroup, t: &Track) -> bool {
        let hit = |r: &Rule| match r {
            Rule::Cond(c) => self.cond_matches(c, t),
            Rule::Group(g) => self.group_matches(g, t),
        };
        // An empty group matches everything, for "any" too.
        g.rules.is_empty() || if g.any { g.rules.iter().any(hit) } else { g.rules.iter().all(hit) }
    }

    /// Tracks matching `root`, in library order (no sort, no limit).
    pub fn matching(&self, root: &RuleGroup) -> Vec<&'a Track> {
        self.tracks.iter().filter(|t| self.group_matches(root, t)).collect()
    }

    /// The playlist's track ids: matches, sorted, then limited.
    pub fn evaluate(&self, rules: &SmartRules) -> Vec<String> {
        let mut hits = self.matching(&rules.root);
        let low = |s: &str| s.to_lowercase();
        match rules.sort {
            SmartSort::Natural => {}
            SmartSort::Title => hits.sort_by_cached_key(|t| low(&t.title)),
            SmartSort::Artist => hits.sort_by_cached_key(|t| (low(&t.artist), low(&t.album))),
            SmartSort::Album => hits.sort_by_cached_key(|t| low(&t.album)),
            SmartSort::Rating => hits.sort_by_key(|t| std::cmp::Reverse(self.stars(t))),
            SmartSort::MostPlayed => hits.sort_by_key(|t| std::cmp::Reverse(self.plays(t))),
            SmartSort::LastPlayed => hits.sort_by_key(|t| std::cmp::Reverse(self.last(t))),
            SmartSort::Added => hits.sort_by_key(|t| std::cmp::Reverse(self.added(t))),
        }
        if let Some(n) = rules.limit {
            hits.truncate(n as usize);
        }
        hits.into_iter().map(|t| t.id.clone()).collect()
    }

    /// Up to `n` values of `key` the user listens to most (plays, likes x3, stars), as an "any of" group.
    fn favorites_group(&self, field: RuleField, n: usize, key: impl Fn(&Track) -> &str) -> RuleGroup {
        let mut score: HashMap<&str, u32> = HashMap::new();
        for t in self.tracks {
            let k = key(t).trim();
            let s = self.plays(t) + 3 * u32::from(self.liked.contains(t.id.as_str())) + u32::from(self.stars(t));
            if !k.is_empty() && s > 0 {
                *score.entry(k).or_default() += s;
            }
        }
        let mut top: Vec<(&str, u32)> = score.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        RuleGroup { any: true, rules: top.into_iter().take(n).map(|(k, _)| cond(field, RuleOp::Is, k)).collect() }
    }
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

pub fn preset_rules(id: &str, ctx: &SmartCtx<'_>) -> SmartRules {
    let (icon, color) = PRESETS.iter().find(|p| p.0 == id).map_or((0, 0), |p| (p.2, p.3));
    let all = |rules: Vec<Rule>| RuleGroup { any: false, rules };
    let (root, sort, limit) = match id {
        "most_played" => (all(vec![cond(RuleField::Plays, RuleOp::AtLeast, "3")]), SmartSort::MostPlayed, Some(50)),
        "fav_styles" => (ctx.favorites_group(RuleField::Genre, 3, |t| &t.genre), SmartSort::MostPlayed, None),
        "fav_artists" => (ctx.favorites_group(RuleField::Artist, 5, |t| &t.artist), SmartSort::MostPlayed, None),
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
    use std::path::PathBuf;

    fn mk(id: &str, title: &str, artist: &str, genre: &str, sr: u32, bits: u8) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "A".into(),
            artist: artist.into(),
            genre: genre.into(),
            duration: 200.0,
            sample_rate: sr,
            bit_depth: bits,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: PathBuf::new(),
        }
    }

    fn play(id: &str, at: u64) -> PlayHistoryEntry {
        PlayHistoryEntry { id: at, track_id: id.into(), played_at_unix: at, played_pct: 100, duration: 200.0 }
    }

    #[test]
    fn evaluates_rules_sort_limit_and_presets() {
        let now = 1000 * DAY;
        let tracks =
            vec![mk("1", "So What", "Miles", "Jazz", 44_100, 16), mk("2", "Blue", "Bill", "Jazz", 96_000, 24), mk("3", "Rain", "Chet", "Pop", 44_100, 24)];
        let liked = vec!["3".to_string()];
        let ratings: BTreeMap<String, u8> = [("t:2".to_string(), 5)].into();
        let history = vec![play("1", now - DAY), play("1", now - 2 * DAY), play("1", now - 3 * DAY), play("2", now - 200 * DAY)];
        let dates: AlbumDates =
            [("1".into(), (1, Some(1959), now - 400 * DAY)), ("2".into(), (2, None, 0)), ("3".into(), (3, Some(2001), now - 5 * DAY))].into();
        let plays: BTreeMap<String, u32> = [("1".to_string(), 3), ("2".to_string(), 1)].into();
        let ctx = SmartCtx::new(&tracks, &liked, &ratings, &plays, &history, &dates, now);
        let ids = |r: &SmartRules| ctx.evaluate(r);
        let rules = |root: RuleGroup| SmartRules { root, ..Default::default() };
        let all = |r: Vec<Rule>| RuleGroup { any: false, rules: r };

        assert_eq!(ids(&rules(all(vec![cond(RuleField::Genre, RuleOp::Is, "jazz")]))), ["1", "2"]);
        assert_eq!(ids(&rules(all(vec![cond(RuleField::Rating, RuleOp::AtLeast, "4")]))), ["2"]);
        assert_eq!(ids(&rules(all(vec![cond(RuleField::Liked, RuleOp::Is, "")]))), ["3"]);
        assert_eq!(ids(&rules(all(vec![cond(RuleField::Year, RuleOp::AtMost, "2000")]))), ["1"], "unknown year never matches");
        assert_eq!(ids(&rules(all(vec![cond(RuleField::LastPlayed, RuleOp::InLast, "30")]))), ["1"]);
        assert_eq!(ids(&rules(all(vec![cond(RuleField::Added, RuleOp::InLast, "30")]))), ["3"], "unknown date (0) is never recent");
        assert_eq!(ids(&rules(all(vec![cond(RuleField::Added, RuleOp::NotInLast, "30")]))), ["1", "2"]);
        assert_eq!(ids(&rules(all(vec![cond(RuleField::Plays, RuleOp::AtLeast, "")]))), ["1", "2", "3"], "blank value is ignored");
        // all(Jazz, any(Liked, 24-bit))
        let nested = all(vec![
            cond(RuleField::Genre, RuleOp::Contains, "jaz"),
            Rule::Group(RuleGroup { any: true, rules: vec![cond(RuleField::Liked, RuleOp::Is, ""), cond(RuleField::BitDepth, RuleOp::AtLeast, "24")] }),
        ]);
        assert_eq!(ids(&rules(nested)), ["2"]);

        let mut sorted = SmartRules { sort: SmartSort::Added, limit: Some(2), ..Default::default() };
        assert_eq!(ids(&sorted), ["3", "2"]);
        sorted.sort = SmartSort::MostPlayed;
        assert_eq!(ids(&sorted), ["1", "2"]);

        assert_eq!(ids(&preset_rules("forgotten", &ctx)), Vec::<String>::new());
        assert_eq!(ids(&preset_rules("high_res", &ctx)), ["2", "3"]);
        assert_eq!(ids(&preset_rules("never_played", &ctx)), ["3"]);
        assert_eq!(ids(&preset_rules("recently_added", &ctx)), ["3"]);
        let fresh = [tracks[0].clone(), mk("4", "New", "Dee", "Pop", 44_100, 16)];
        let ctx2 = SmartCtx::new(&fresh, &liked, &ratings, &plays, &history, &dates, now);
        assert_eq!(ctx2.evaluate(&preset_rules("recently_added", &ctx2)), ["4"], "scanned since launch counts as just added");
        let styles = preset_rules("fav_styles", &ctx);
        assert_eq!(styles.root.rules[0], cond(RuleField::Genre, RuleOp::Is, "Jazz"));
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
