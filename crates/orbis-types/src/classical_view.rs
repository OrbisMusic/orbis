//! What the Composers and Compositions pages ask the catalog, and the text rules that name their groups (shared by the
//! catalog's writer, which stores each track's composers and work, and by the pages' old in-memory oracle).

use serde::{Deserialize, Serialize};

/// Two-way sort shared by Composers (name / track count) and Compositions (title / performances).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ClassicalSort {
    #[default]
    ByName,
    ByCount,
}

impl ClassicalSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByName => Self::ByCount,
            Self::ByCount => Self::ByName,
        }
    }
}

/// Which groups a page lists and in which order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClassicalQuery {
    /// Only tracks of a work or of the Classical genre.
    pub classical_only: bool,
    pub focus_lossless: bool,
    pub focus_hires: bool,
    pub focus_format: Option<String>,
    pub focus_genre: Option<String>,
    pub min_rating: u8,
    /// Keep groups with a liked track (Compositions: or a favourited work).
    pub fav_only: bool,
    pub sort: ClassicalSort,
    pub filter: String,
    /// Compositions with `fav_only`: the favourited work keys.
    pub liked_works: Vec<String>,
}

impl Default for ClassicalQuery {
    fn default() -> Self {
        Self {
            classical_only: true,
            focus_lossless: false,
            focus_hires: false,
            focus_format: None,
            focus_genre: None,
            min_rating: 0,
            fav_only: false,
            sort: ClassicalSort::ByName,
            filter: String::new(),
            liked_works: Vec::new(),
        }
    }
}

impl ClassicalQuery {
    /// The same scope and Focus chips without the group-level filters: the question "which tracks does this group have".
    pub fn scope_only(&self) -> Self {
        Self { fav_only: false, filter: String::new(), liked_works: Vec::new(), ..self.clone() }
    }
}

/// Which kind of group a read names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClassicalKind {
    Composer,
    Composition,
}

/// One work row of the Compositions page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkRow {
    pub key: String,
    pub title: String,
    pub composer: String,
    /// Catalogue number from the work tags ("BWV 1007"); empty when untagged.
    pub catalog: String,
    /// The length of the work's first recording.
    pub duration: f64,
    pub track_count: u64,
    pub recording_count: u64,
    /// The first track with a cover, else the first.
    pub lead_id: String,
}

/// One open group: its tracks, and for a work its row's place in the list `ClassicalGroup` was asked with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClassicalGroupRows {
    pub tracks: Vec<crate::Track>,
    /// `None` when the list does not hold the work (or for a composer).
    pub rank: Option<u64>,
}

/// A composer name worth a group: not blank and not a placeholder.
pub fn clean_composer_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let low = trimmed.to_lowercase();
    if matches!(low.as_str(), "unknown" | "unknown artist" | "various" | "various artists" | "music") {
        return None;
    }
    Some(trimmed.to_string())
}

/// Strips parenthetical edition/audio markers so multiple recordings cluster under one composition.
pub fn normalize_composition_title(raw: &str) -> String {
    let base = raw.split(['(', '[']).next().unwrap_or(raw).trim();
    let cleaned = base.trim_end_matches(['.', '-', ' ']).trim();
    if cleaned.is_empty() { raw.trim().to_string() } else { cleaned.to_string() }
}

/// "CD 2", "disc12", "Disk 3": a box set's disc marker and nothing else.
fn is_disc_marker(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    ["cd", "disc", "disk"].iter().any(|m| l.strip_prefix(m).map(str::trim).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
}

/// Album name without a trailing box set disc marker ("Complete Symphonies - CD 3", "The Ring (Disc 4)"),
/// so a performance spread over discs stays one recording. Other brackets like "(1963)" are kept: they
/// can tell two cycles by the same artist apart.
pub fn album_without_disc(album: &str) -> &str {
    const SEP: [char; 6] = [' ', ',', '-', ':', '/', '–'];
    let trimmed = album.trim_end();
    if trimmed.ends_with([')', ']'])
        && let Some(open) = trimmed.rfind(['(', '['])
        && is_disc_marker(&trimmed[open + 1..trimmed.len() - 1])
    {
        let head = trimmed[..open].trim_end();
        if !head.is_empty() {
            return head;
        }
    }
    // ASCII lowering keeps byte offsets valid for slicing `trimmed`.
    let lower = trimmed.to_ascii_lowercase();
    for marker in ["cd", "disc", "disk"] {
        if let Some(at) = lower.rfind(marker)
            && at > 0
            && trimmed[..at].ends_with(SEP)
            && is_disc_marker(&trimmed[at..])
        {
            let head = trimmed[..at].trim_end_matches(SEP);
            if !head.is_empty() {
                return head;
            }
        }
    }
    trimmed
}

/// "BWV 1007", "bwv1007", "K. 550" -> "bwv1007" / "k550": lowercase letters and digits only.
pub fn catalog_norm(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// `needle` inside `hay` not followed by another digit, so "op12" does not hit "op125".
pub fn catalog_hit(hay: &str, needle: &str) -> bool {
    hay.match_indices(needle).any(|(i, _)| !hay[i + needle.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// The normalised catalogue number a text search means, if it looks like one ("op 92" -> "op92").
pub fn catalog_query(lowered: &str) -> Option<String> {
    let norm = catalog_norm(lowered);
    (norm.len() >= 2 && norm.chars().any(|c| c.is_ascii_digit())).then_some(norm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_catalogue_numbers_normalise() {
        assert_eq!(normalize_composition_title("Bond - Viva! (Official Audio)."), "Bond - Viva!");
        assert_eq!(catalog_query("op 92").as_deref(), Some("op92"));
        assert_eq!(catalog_query("op"), None);
        assert!(!catalog_hit("op92", "op9") && catalog_hit("op92", "op92"));
        assert_eq!(album_without_disc("Complete Symphonies - CD 3"), "Complete Symphonies");
        assert_eq!(clean_composer_name(" Various Artists "), None);
    }
}
