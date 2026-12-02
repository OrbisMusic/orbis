use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mix {
    /// Stable id ("favorites", "genre:Jazz", …) so saves and the playing mix survive a daily rebuild.
    #[serde(default)]
    pub key: String,
    /// Index of the bundled `mixes/mix-N.jpg` backdrop, used when `cover_path` is `None`.
    #[serde(default)]
    pub art: u8,
    pub first: String,
    pub last: String,
    /// The line under the description: the mix's lead artists.
    pub genre: String,
    pub description: String,
    pub ids: Vec<String>,
    pub cover_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Playlist {
    pub key: String,
    pub name: String,
    pub songs: Vec<String>,
    /// Set for a smart playlist: `songs` is then re-derived from these rules, never edited by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smart: Option<SmartRules>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SmartRules {
    /// Index into the UI's swatch / icon lists.
    pub color: u8,
    pub icon: u8,
    pub root: RuleGroup,
    pub limit: Option<u32>,
    pub sort: SmartSort,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct RuleGroup {
    /// Any rule may match (otherwise all must).
    pub any: bool,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Rule {
    Cond(Condition),
    Group(RuleGroup),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Condition {
    pub field: RuleField,
    pub op: RuleOp,
    pub value: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuleField {
    Title,
    Artist,
    Album,
    Genre,
    Format,
    Rating,
    Plays,
    LastPlayed,
    Added,
    Year,
    SampleRate,
    BitDepth,
    Duration,
    Liked,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuleOp {
    Contains,
    NotContains,
    Is,
    IsNot,
    AtLeast,
    AtMost,
    InLast,
    NotInLast,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum SmartSort {
    #[default]
    Natural,
    Title,
    Artist,
    Album,
    Rating,
    MostPlayed,
    LastPlayed,
    Added,
}
