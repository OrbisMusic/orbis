use super::catalog::CuratedStation;
use orbis_types::RadioStation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RadioTab {
    #[default]
    MyStations,
    Browse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadioAddField {
    Name,
    Url,
    Genre,
}

#[derive(Debug, Clone, Default)]
pub struct RadioViewState {
    pub tab: RadioTab,
    pub filter: String,
    pub filter_active: bool,
    pub adding: bool,
    pub active_field: Option<RadioAddField>,
    pub draft_name: String,
    pub draft_url: String,
    pub draft_genre: String,
}

impl RadioViewState {
    pub fn field_mut(&mut self, f: RadioAddField) -> &mut String {
        match f {
            RadioAddField::Name => &mut self.draft_name,
            RadioAddField::Url => &mut self.draft_url,
            RadioAddField::Genre => &mut self.draft_genre,
        }
    }

    pub fn open_add_form(&mut self) {
        self.adding = true;
        self.filter_active = false;
        self.active_field = Some(RadioAddField::Name);
    }

    pub fn close_add_form(&mut self) {
        self.adding = false;
        self.active_field = None;
        self.draft_name.clear();
        self.draft_url.clear();
        self.draft_genre.clear();
    }

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }

    pub fn reset_transient(&mut self) {
        self.filter_active = false;
        self.active_field = None;
    }
}

pub fn is_valid_stream_url(url: &str) -> bool {
    let t = url.trim();
    (t.starts_with("https://") || t.starts_with("http://")) && t.len() > 10 && !t.contains(' ')
}

pub fn filter_saved_stations<'a>(stations: &'a [RadioStation], query: &str) -> Vec<&'a RadioStation> {
    let q = query.trim().to_lowercase();
    stations
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.name.to_lowercase().contains(&q)
                || s.genre.to_lowercase().contains(&q)
                || s.location.to_lowercase().contains(&q)
        })
        .collect()
}

pub fn filter_directory_stations<'a>(stations: &'a [CuratedStation], query: &str) -> Vec<&'a CuratedStation> {
    let q = query.trim().to_lowercase();
    stations
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.name.to_lowercase().contains(&q)
                || s.genre.to_lowercase().contains(&q)
                || s.location.to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_stream_urls_and_filters_stations() {
        assert!(is_valid_stream_url("https://stream.radioparadise.com/aac-320"));
        assert!(!is_valid_stream_url("file:///etc/passwd"));
        assert!(!is_valid_stream_url("ftp://example.com/live"));
        assert!(!is_valid_stream_url("https://bad url.com/a"));

        let list = vec![RadioStation {
            id: "1".into(),
            name: "Jazz24".into(),
            stream_url: "https://example.com/j".into(),
            genre: "Jazz".into(),
            location: "Seattle".into(),
            codec: "AAC".into(),
        }];
        assert_eq!(filter_saved_stations(&list, "seattle").len(), 1);
        assert_eq!(filter_saved_stations(&list, "metal").len(), 0);
    }
}
