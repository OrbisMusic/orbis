use orbis_types::UserTag;

pub const TAG_SWATCHES: &[u32] = &[0x9c82f2, 0xe6a145, 0x38bdf8, 0x34d399, 0xf472b6, 0xf97316];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UserTagSort {
    #[default]
    ByName,
    ByTracks,
}

impl UserTagSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByName => Self::ByTracks,
            Self::ByTracks => Self::ByName,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByName => "composers.sort_name",
            Self::ByTracks => "composers.sort_tracks",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UserTagsViewState {
    pub tags: Vec<UserTag>,
    pub sort: UserTagSort,
    pub filter: String,
    pub filter_active: bool,
    pub creating: bool,
    pub draft_name: String,
    pub draft_color_idx: usize,
    pub selected_tag_id: Option<String>,
    pub adding_tracks: bool,
    pub picker_query: String,
}

impl UserTagsViewState {
    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn close_creator(&mut self) {
        self.creating = false;
        self.draft_name.clear();
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
        self.creating = false;
        self.adding_tracks = false;
    }

    pub fn active_color(&self) -> u32 {
        TAG_SWATCHES[self.draft_color_idx % TAG_SWATCHES.len()]
    }
}

pub fn filter_and_sort_tags<'a>(tags: &'a [UserTag], sort: UserTagSort, query: &str) -> Vec<&'a UserTag> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<&'a UserTag> = tags
        .iter()
        .filter(|t| q.is_empty() || t.name.to_lowercase().contains(&q))
        .collect();
    match sort {
        UserTagSort::ByName => out.sort_by_key(|t| t.name.to_lowercase()),
        UserTagSort::ByTracks => out.sort_by(|a, b| {
            b.track_ids.len().cmp(&a.track_ids.len()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_sorts_user_tags_deterministically() {
        let tags = vec![
            UserTag { id: "t1".into(), name: "Vinyl Rip".into(), color_hex: 0x9c82f2, track_ids: vec!["a".into()] },
            UserTag { id: "t2".into(), name: "Late Night".into(), color_hex: 0x38bdf8, track_ids: vec!["a".into(), "b".into()] },
        ];
        assert_eq!(filter_and_sort_tags(&tags, UserTagSort::ByName, "")[0].name, "Late Night");
        assert_eq!(filter_and_sort_tags(&tags, UserTagSort::ByTracks, "")[0].name, "Late Night");
        assert_eq!(filter_and_sort_tags(&tags, UserTagSort::ByName, "vinyl").len(), 1);
    }
}
