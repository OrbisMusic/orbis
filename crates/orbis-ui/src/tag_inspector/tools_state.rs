use orbis_types::{
    ActionGroup, AutoNumberPlan, CaseMode, DEFAULT_TEXT_FIELDS, FileSample, FilenameToTagPlan, TagAction, TagPlan, builtin_action_groups,
};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolsMode {
    #[default]
    FilenameToTag,
    AutoNumber,
    QuickActions,
}

#[derive(Debug, Clone)]
pub struct ToolsState {
    pub mode: ToolsMode,
    pub pattern: String,
    pub start_str: String,
    pub pad_width: u8,
    pub reset_per_disc: bool,
    pub write_total: bool,
    pub groups: Vec<ActionGroup>,
    pub selected_group_ids: HashSet<String>,
    pub fix_cp1258: bool,
    pub trim_spaces: bool,
    pub strip_prefix: bool,
    pub case_mode: Option<CaseMode>,
    pub replace_from: String,
    pub replace_to: String,
    pub replace_case_sensitive: bool,
}

impl Default for ToolsState {
    fn default() -> Self {
        Self {
            mode: ToolsMode::FilenameToTag,
            pattern: "%track% - %title%".to_string(),
            start_str: "1".to_string(),
            pad_width: 2,
            reset_per_disc: true,
            write_total: true,
            groups: builtin_action_groups(),
            selected_group_ids: HashSet::new(),
            fix_cp1258: false,
            trim_spaces: false,
            strip_prefix: false,
            case_mode: None,
            replace_from: String::new(),
            replace_to: String::new(),
            replace_case_sensitive: false,
        }
    }
}

impl ToolsState {
    pub fn build_plan(&self) -> Option<TagPlan> {
        match self.mode {
            ToolsMode::FilenameToTag => {
                let pat = self.pattern.trim();
                (!pat.is_empty() && pat.contains('%')).then(|| TagPlan::FilenameToTag(FilenameToTagPlan { pattern: pat.to_string() }))
            }
            ToolsMode::AutoNumber => {
                let start_track = self.start_str.trim().parse::<u32>().unwrap_or(1).max(1);
                Some(TagPlan::AutoNumber(AutoNumberPlan {
                    start_track,
                    pad_width: self.pad_width.clamp(1, 4),
                    reset_per_disc: self.reset_per_disc,
                    write_total: self.write_total,
                    target_disc: None,
                }))
            }
            ToolsMode::QuickActions => {
                let actions = self.collect_selected_actions();
                (!actions.is_empty()).then_some(TagPlan::Actions(actions))
            }
        }
    }

    pub fn has_dirty(&self) -> bool {
        self.build_plan().is_some()
    }

    pub fn collect_selected_actions(&self) -> Vec<TagAction> {
        let mut out = Vec::new();
        for g in &self.groups {
            if self.selected_group_ids.contains(&g.id) {
                out.extend(g.actions.clone());
            }
        }
        let text = DEFAULT_TEXT_FIELDS.to_vec();
        if self.fix_cp1258 {
            out.push(TagAction::FixVietnameseMojibake { fields: text.clone() });
        }
        if self.strip_prefix {
            out.push(TagAction::StripTrackPrefixes { fields: vec![orbis_types::TagFieldId::Title] });
        }
        if self.trim_spaces {
            out.push(TagAction::TrimWhitespace { fields: text.clone() });
            out.push(TagAction::RemoveDuplicateSpaces { fields: text.clone() });
        }
        if !self.replace_from.is_empty() {
            out.push(TagAction::Replace {
                fields: text.clone(),
                from: self.replace_from.clone(),
                to: self.replace_to.clone(),
                case_sensitive: self.replace_case_sensitive,
            });
        }
        if let Some(mode) = self.case_mode {
            out.push(TagAction::CaseConversion { fields: text, mode });
        }
        out
    }

    pub fn preview_filename_samples(&self, samples: &[FileSample]) -> Vec<(String, String)> {
        let leaf_pat = self.pattern.trim().rsplit('/').next().unwrap_or("");
        samples
            .iter()
            .take(5)
            .map(|s| {
                let stem = s.filename.rsplit_once('.').map_or(s.filename.as_str(), |(a, _)| a);
                let parsed: Vec<_> = orbis_types::extract_pattern_vars(stem, leaf_pat)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(k, _)| !k.eq_ignore_ascii_case("dummy"))
                    .collect();
                let summary = if parsed.is_empty() {
                    "—".to_string()
                } else {
                    parsed.into_iter().map(|(k, v)| format!("{k}={}", v.trim())).collect::<Vec<_>>().join(" · ")
                };
                (s.filename.clone(), summary)
            })
            .collect()
    }
}
