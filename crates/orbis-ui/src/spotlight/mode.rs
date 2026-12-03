//! Query prefix parsing, hit variants, and local filtering for Spotlight's `@`, `/`, `#`, and `\` commands.

use orbis_types::library_query::GroupRow;
use orbis_types::{Playlist, UserTag};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpotlightMode {
    #[default]
    All,
    Artists,
    Albums,
    GenresAndTags,
    PlaylistsAndActions,
}

impl SpotlightMode {
    pub fn prefix(self) -> Option<char> {
        match self {
            Self::All => None,
            Self::Artists => Some('@'),
            Self::Albums => Some('/'),
            Self::GenresAndTags => Some('#'),
            Self::PlaylistsAndActions => Some('\\'),
        }
    }

    pub fn label_key(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Artists => Some("spotlight.mode.artists"),
            Self::Albums => Some("spotlight.mode.albums"),
            Self::GenresAndTags => Some("spotlight.mode.genres"),
            Self::PlaylistsAndActions => Some("spotlight.mode.actions"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickAction {
    PlayPause,
    NextTrack,
    PrevTrack,
    ShuffleLibrary,
    PlayFavorites,
    ToggleShuffle,
    CycleRepeat,
}

impl QuickAction {
    pub const ALL: [Self; 7] =
        [Self::PlayPause, Self::NextTrack, Self::PrevTrack, Self::PlayFavorites, Self::ShuffleLibrary, Self::ToggleShuffle, Self::CycleRepeat];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::PlayPause => "spotlight.action.play_pause",
            Self::NextTrack => "spotlight.action.next",
            Self::PrevTrack => "spotlight.action.prev",
            Self::ShuffleLibrary => "spotlight.action.shuffle_all",
            Self::PlayFavorites => "spotlight.action.favorites",
            Self::ToggleShuffle => "spotlight.action.toggle_shuffle",
            Self::CycleRepeat => "spotlight.action.cycle_repeat",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::PlayPause => "play-fill",
            Self::NextTrack => "next-fill",
            Self::PrevTrack => "prev-fill",
            Self::ShuffleLibrary | Self::ToggleShuffle => "shuffle",
            Self::PlayFavorites => "heart",
            Self::CycleRepeat => "repeat",
        }
    }

    fn search_aliases(self) -> &'static str {
        match self {
            Self::PlayPause => "play pause resume toggle stop phat tam dung",
            Self::NextTrack => "next skip forward bai tiep",
            Self::PrevTrack => "previous back bai truoc",
            Self::ShuffleLibrary => "shuffle all library random ngau nhien thu vien",
            Self::PlayFavorites => "favorites liked heart yeu thich",
            Self::ToggleShuffle => "shuffle mode bat tat ngau nhien",
            Self::CycleRepeat => "repeat loop mode lap lai",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpotlightHit {
    Track(String),
    Artist { key: String, name: String, track_count: u64, album_count: u64, lead_id: String },
    Album { key: String, title: String, artist: String, track_count: u64, lead_id: String },
    Genre { name: String, track_count: u64, album_count: u64, lead_id: String },
    UserTag { id: String, name: String, color_hex: u32, track_count: usize },
    Playlist { key: String, name: String, track_count: usize, is_smart: bool },
    Action(QuickAction),
}

/// Parses a Spotlight input string into `(mode, trimmed_filter_term)`.
/// Only a leading `@`, `/`, `#`, or `\` switches mode; plain text stays `SpotlightMode::All`.
pub fn parse_query(raw: &str) -> (SpotlightMode, &str) {
    let trimmed = raw.trim_start();
    let Some(first) = trimmed.chars().next() else {
        return (SpotlightMode::All, "");
    };
    let mode = match first {
        '@' => SpotlightMode::Artists,
        '/' => SpotlightMode::Albums,
        '#' => SpotlightMode::GenresAndTags,
        '\\' => SpotlightMode::PlaylistsAndActions,
        _ => return (SpotlightMode::All, trimmed.trim_end()),
    };
    (mode, trimmed[first.len_utf8()..].trim())
}

pub fn filter_genres_and_tags(genres: &[GroupRow], tags: &[UserTag], term: &str, limit: usize) -> Vec<SpotlightHit> {
    let needle = term.trim().to_lowercase();
    let mut hits = Vec::new();
    for tg in tags {
        if !tg.track_ids.is_empty() && (needle.is_empty() || tg.name.to_lowercase().contains(&needle)) {
            hits.push(SpotlightHit::UserTag { id: tg.id.clone(), name: tg.name.clone(), color_hex: tg.color_hex, track_count: tg.track_ids.len() });
            if hits.len() >= limit {
                return hits;
            }
        }
    }
    for g in genres {
        if needle.is_empty() || g.name.to_lowercase().contains(&needle) {
            hits.push(SpotlightHit::Genre { name: g.name.clone(), track_count: g.track_count, album_count: g.album_count, lead_id: g.lead_id.clone() });
            if hits.len() >= limit {
                break;
            }
        }
    }
    hits
}

pub fn build_actions_and_playlists(playlists: &[Playlist], term: &str, label_for: impl Fn(QuickAction) -> String, limit: usize) -> Vec<SpotlightHit> {
    let needle = term.trim().to_lowercase();
    let mut hits = Vec::new();
    for pl in playlists {
        if !pl.songs.is_empty() && (needle.is_empty() || pl.name.to_lowercase().contains(&needle)) {
            hits.push(SpotlightHit::Playlist { key: pl.key.clone(), name: pl.name.clone(), track_count: pl.songs.len(), is_smart: pl.smart.is_some() });
            if hits.len() >= limit {
                return hits;
            }
        }
    }
    for action in QuickAction::ALL {
        let label = label_for(action).to_lowercase();
        if needle.is_empty() || label.contains(&needle) || action.search_aliases().contains(&needle) {
            hits.push(SpotlightHit::Action(action));
            if hits.len() >= limit {
                break;
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_query_recognises_all_prefixes_and_plain_text() {
        assert_eq!(parse_query(""), (SpotlightMode::All, ""));
        assert_eq!(parse_query("   bohemian "), (SpotlightMode::All, "bohemian"));
        assert_eq!(parse_query("@"), (SpotlightMode::Artists, ""));
        assert_eq!(parse_query("  @  pink floyd "), (SpotlightMode::Artists, "pink floyd"));
        assert_eq!(parse_query("/abbey road"), (SpotlightMode::Albums, "abbey road"));
        assert_eq!(parse_query("#jazz"), (SpotlightMode::GenresAndTags, "jazz"));
        assert_eq!(parse_query("\\chill"), (SpotlightMode::PlaylistsAndActions, "chill"));
        assert_eq!(parse_query("rock @roll"), (SpotlightMode::All, "rock @roll"));
    }

    #[test]
    fn filter_genres_and_tags_puts_non_empty_tags_first_and_respects_limit() {
        let tags = vec![
            UserTag { id: "t1".into(), name: "Late Night".into(), color_hex: 0x112233, track_ids: vec!["a".into()] },
            UserTag { id: "t2".into(), name: "Empty Tag".into(), color_hex: 0x112233, track_ids: vec![] },
        ];
        let genres = vec![
            GroupRow { key: "Jazz".into(), name: "Jazz".into(), track_count: 10, album_count: 2, lead_id: "l1".into() },
            GroupRow { key: "Nightcore".into(), name: "Nightcore".into(), track_count: 5, album_count: 1, lead_id: "l2".into() },
        ];
        let all = filter_genres_and_tags(&genres, &tags, "", 10);
        assert_eq!(all.len(), 3);
        assert!(matches!(&all[0], SpotlightHit::UserTag { name, .. } if name == "Late Night"));

        let filtered = filter_genres_and_tags(&genres, &tags, "night", 10);
        assert_eq!(filtered.len(), 2);
        assert!(matches!(&filtered[0], SpotlightHit::UserTag { name, .. } if name == "Late Night"));
        assert!(matches!(&filtered[1], SpotlightHit::Genre { name, .. } if name == "Nightcore"));
    }

    #[test]
    fn build_actions_and_playlists_filters_both_playlists_and_quick_actions() {
        let pls = vec![Playlist { key: "p1".into(), name: "Shuffle Vibe".into(), songs: vec!["s1".into()], smart: None }];
        let hits = build_actions_and_playlists(&pls, "shuffle", |a| format!("{a:?}"), 10);
        assert!(matches!(&hits[0], SpotlightHit::Playlist { name, .. } if name == "Shuffle Vibe"));
        assert!(hits.iter().any(|h| matches!(h, SpotlightHit::Action(QuickAction::ShuffleLibrary))));
        assert!(hits.iter().any(|h| matches!(h, SpotlightHit::Action(QuickAction::ToggleShuffle))));
    }
}
