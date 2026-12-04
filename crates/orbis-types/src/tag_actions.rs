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
                TagAction::CaseConversion { fields: vec![TagFieldId::Title, TagFieldId::Artist, TagFieldId::AlbumArtist, TagFieldId::Album], mode: CaseMode::TitleCase },
            ],
            builtin: true,
        },
    ]
}
