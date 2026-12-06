use crate::TagFieldId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaseMode {
    #[default]
    TitleCase,
    SentenceCase,
    Upper,
    Lower,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TagAction {
    Replace { fields: Vec<TagFieldId>, from: String, to: String, case_sensitive: bool },
    CaseConversion { fields: Vec<TagFieldId>, mode: CaseMode },
    FormatValue { target: TagFieldId, format: String },
    TrimWhitespace { fields: Vec<TagFieldId> },
    SplitFieldBySeparator { field: TagFieldId, separator: String },
    MergeDuplicateTags { fields: Vec<TagFieldId>, separator: String },
    RemoveFields { fields: Vec<TagFieldId> },
    RemoveDuplicateSpaces { fields: Vec<TagFieldId> },
    StripTrackPrefixes { fields: Vec<TagFieldId> },
    FixVietnameseMojibake { fields: Vec<TagFieldId> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
#[derive(Default)]
pub struct ActionGroup {
    pub id: String,
    pub name: String,
    pub actions: Vec<TagAction>,
    pub builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FilenameToTagPlan {
    pub pattern: String,
}

impl Default for FilenameToTagPlan {
    fn default() -> Self {
        Self { pattern: "%track% - %title%".to_string() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AutoNumberPlan {
    pub start_track: u32,
    pub pad_width: u8,
    pub reset_per_disc: bool,
    pub write_total: bool,
    pub target_disc: Option<u32>,
}

impl Default for AutoNumberPlan {
    fn default() -> Self {
        Self { start_track: 1, pad_width: 2, reset_per_disc: true, write_total: true, target_disc: None }
    }
}

pub const DEFAULT_TEXT_FIELDS: &[TagFieldId] = &[TagFieldId::Title, TagFieldId::Artist, TagFieldId::AlbumArtist, TagFieldId::Album, TagFieldId::Comment];

pub fn builtin_action_groups() -> Vec<ActionGroup> {
    let text = DEFAULT_TEXT_FIELDS.to_vec();
    vec![
        ActionGroup {
            id: "builtin.fix-cp1258".to_string(),
            name: "Fix Vietnamese CP1258 Mojibake".to_string(),
            actions: vec![
                TagAction::FixVietnameseMojibake { fields: text.clone() },
                TagAction::TrimWhitespace { fields: text.clone() },
                TagAction::RemoveDuplicateSpaces { fields: text.clone() },
            ],
            builtin: true,
        },
        ActionGroup {
            id: "builtin.clean-whitespace".to_string(),
            name: "Clean & Strip Track Prefixes".to_string(),
            actions: vec![
                TagAction::StripTrackPrefixes { fields: vec![TagFieldId::Title] },
                TagAction::TrimWhitespace { fields: text.clone() },
                TagAction::RemoveDuplicateSpaces { fields: text.clone() },
            ],
            builtin: true,
        },
        ActionGroup {
            id: "builtin.smart-title-case".to_string(),
            name: "Smart Title Case".to_string(),
            actions: vec![
                TagAction::TrimWhitespace { fields: text.clone() },
                TagAction::RemoveDuplicateSpaces { fields: text.clone() },
                TagAction::CaseConversion {
                    fields: vec![TagFieldId::Title, TagFieldId::Artist, TagFieldId::AlbumArtist, TagFieldId::Album],
                    mode: CaseMode::TitleCase,
                },
            ],
            builtin: true,
        },
    ]
}

#[derive(Debug)]
enum PatTok<'a> {
    Var(&'a str),
    Lit(&'a str),
}

pub fn extract_pattern_vars<'a>(input: &'a str, pat: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let toks = tokenize_pat(pat);
    match_tokens(input, &toks)
}

fn tokenize_pat(mut pat: &str) -> Vec<PatTok<'_>> {
    let mut toks = Vec::new();
    while let Some(s) = pat.find('%') {
        if s > 0 {
            toks.push(PatTok::Lit(&pat[..s]));
        }
        let rest = &pat[s + 1..];
        let Some(e) = rest.find('%') else {
            toks.push(PatTok::Lit(&pat[s..]));
            return toks;
        };
        toks.push(PatTok::Var(&rest[..e]));
        pat = &rest[e + 1..];
    }
    if !pat.is_empty() {
        toks.push(PatTok::Lit(pat));
    }
    toks
}

fn match_tokens<'a>(input: &'a str, toks: &[PatTok<'a>]) -> Option<Vec<(&'a str, &'a str)>> {
    match toks.split_first() {
        None => input.is_empty().then(Vec::new),
        Some((PatTok::Lit(lit), rest)) => input.strip_prefix(lit).and_then(|tail| match_tokens(tail, rest)),
        Some((PatTok::Var(name), [])) => Some(vec![(*name, input)]),
        Some((PatTok::Var(name), [PatTok::Lit(delim), ..])) => {
            for (idx, _) in input.match_indices(delim) {
                if let Some(mut tail_caps) = match_tokens(&input[idx..], &toks[1..]) {
                    tail_caps.insert(0, (*name, &input[..idx]));
                    return Some(tail_caps);
                }
            }
            None
        }
        Some((PatTok::Var(_), [PatTok::Var(_), ..])) => None,
    }
}
