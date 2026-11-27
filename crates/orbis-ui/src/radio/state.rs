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
        self.adding = false;
        self.active_field = None;
    }
}

pub fn is_valid_stream_url(url: &str) -> bool {
    let t = url.trim();
    (t.starts_with("https://") || t.starts_with("http://"))
        && t.len() > 10
        && !t.chars().any(char::is_whitespace)
}

/// Generates a monotonic non-colliding custom station ID (`custom-<max+1>-<slug>`).
pub fn next_custom_station_id(stations: &[RadioStation], name: &str) -> String {
    let max_n = stations
        .iter()
        .filter_map(|s| s.id.strip_prefix("custom-"))
        .filter_map(|rest| rest.split('-').next()?.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    let slug: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
        .map(|c| if c == ' ' { '-' } else { c.to_ascii_lowercase() })
        .take(28)
        .collect();
    let clean = slug.trim_matches('-');
    format!("custom-{}-{}", max_n + 1, if clean.is_empty() { "station" } else { clean })
}

/// Removes the first station matching `id` or (case-insensitively) `url`, returning its removed `id`.
pub fn remove_station_matching(stations: &mut Vec<RadioStation>, id: &str, url: Option<&str>) -> Option<String> {
    let pos = stations.iter().position(|s| {
        s.id == id || url.is_some_and(|u| s.stream_url.eq_ignore_ascii_case(u))
    })?;
    Some(stations.remove(pos).id)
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

    fn mk(id: &str, name: &str, url: &str) -> RadioStation {
        RadioStation { id: id.into(), name: name.into(), stream_url: url.into(), genre: "Jazz".into(), location: "US".into(), codec: "AAC".into() }
    }

    #[test]
    fn validates_stream_urls_including_whitespace_and_filters() {
        assert!(is_valid_stream_url("https://stream.radioparadise.com/aac-320"));
        assert!(!is_valid_stream_url("file:///etc/passwd"));
        assert!(!is_valid_stream_url("ftp://example.com/live"));
        assert!(!is_valid_stream_url("https://bad url.com/a"));
        assert!(!is_valid_stream_url("https://example.com/a\nb"));
        assert!(!is_valid_stream_url("https://example.com/a\tb"));

        let list = vec![mk("1", "Jazz24", "https://example.com/j")];
        assert_eq!(filter_saved_stations(&list, "jazz").len(), 1);
        assert_eq!(filter_saved_stations(&list, "metal").len(), 0);
    }

    #[test]
    fn custom_station_id_never_collides_after_delete_and_url_removal_works() {
        let mut stations = vec![
            mk("custom-1-jazz", "Jazz", "https://stream.example.com/1"),
            mk("custom-2-jazz", "Jazz", "https://stream.example.com/2"),
        ];
        stations.remove(0);
        let third_id = next_custom_station_id(&stations, "Jazz");
        assert_eq!(third_id, "custom-3-jazz");

        // Directory un-save removes custom station sharing the same URL even with different ID
        let removed = remove_station_matching(&mut stations, "rp-main", Some("https://STREAM.example.com/2"));
        assert_eq!(removed.as_deref(), Some("custom-2-jazz"));
        assert!(stations.is_empty());
    }
}
