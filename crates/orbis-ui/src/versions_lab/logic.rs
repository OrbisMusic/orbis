use crate::compositions::logic::normalize_composition_title;
use std::collections::HashMap;

/// One song across all editions: `cells[e]` is its index in edition `e`'s track list, if that edition has it.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionRow {
    pub title: String,
    pub cells: Vec<Option<usize>>,
}

/// "So What (2009 Remaster)" and "so what" are the same song.
fn song_key(title: &str) -> String {
    normalize_composition_title(title).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Lines up each edition's tracks (given in display order) by song title. Rows follow the first edition's
/// order; songs only some editions have (bonus tracks) are appended in the order they are first seen.
pub fn align_versions(editions: &[Vec<&str>]) -> Vec<VersionRow> {
    let mut rows: Vec<VersionRow> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (e, titles) in editions.iter().enumerate() {
        for (i, title) in titles.iter().enumerate() {
            let key = song_key(title);
            let r = match by_key.get(&key) {
                // A repeated title inside one edition (two "Intro"s) gets its own row instead of overwriting.
                Some(&r) if rows[r].cells[e].is_none() => r,
                _ => {
                    rows.push(VersionRow { title: normalize_composition_title(title), cells: vec![None; editions.len()] });
                    by_key.entry(key).or_insert(rows.len() - 1);
                    rows.len() - 1
                }
            };
            rows[r].cells[e] = Some(i);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_songs_across_remasters_and_keeps_bonus_tracks() {
        let cd = vec!["So What", "Freddie Freeloader", "Blue in Green"];
        let remaster = vec!["So What (2009 Remaster)", "Freddie Freeloader (2009 Remaster)", "Blue In Green", "Flamenco Sketches (Alternate Take)"];
        let rows = align_versions(&[cd, remaster]);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].title, "So What");
        assert_eq!(rows[0].cells, vec![Some(0), Some(0)]);
        assert_eq!(rows[2].cells, vec![Some(2), Some(2)], "case differences still match");
        assert_eq!(rows[3].cells, vec![None, Some(3)], "bonus track only on the remaster");
    }

    #[test]
    fn repeated_title_in_one_edition_gets_its_own_row() {
        let rows = align_versions(&[vec!["Intro", "Song", "Intro"], vec!["Intro", "Song"]]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].cells, vec![Some(0), Some(0)]);
        assert_eq!(rows[2].cells, vec![Some(2), None]);
    }
}
