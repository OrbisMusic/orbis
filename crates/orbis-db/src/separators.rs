//! Extra multi-value separators for genre and credit tags, chosen in Settings › Library.
//! `;` always splits; these add to it.

use std::sync::RwLock;

/// The separators a user may turn on. A fixed list keeps typos like an empty string out of the scanner.
pub const SEPARATOR_CHOICES: [&str; 4] = ["/", ",", "&", "+"];

static EXTRA: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());

/// shortcut: process-wide setting, so a separate `orbis` daemon keeps the defaults; pass it through
/// `OrbisCommand` if the daemon ever scans on its own.
pub fn set_extra_separators(chosen: &[String]) {
    let picked = pick(chosen);
    if let Ok(mut g) = EXTRA.write() {
        *g = picked;
    }
}

fn pick(chosen: &[String]) -> Vec<&'static str> {
    SEPARATOR_CHOICES.into_iter().filter(|c| chosen.iter().any(|s| s == c)).collect()
}

/// `raw` split on `;` and on every enabled extra separator, trimmed, empties dropped.
pub(crate) fn split_values(raw: &str) -> Vec<&str> {
    let extra = EXTRA.read().map(|g| g.clone()).unwrap_or_default();
    split_with(raw, &extra)
}

fn split_with<'a>(raw: &'a str, extra: &[&str]) -> Vec<&'a str> {
    let mut parts: Vec<&str> = raw.split(';').collect();
    for sep in extra {
        parts = parts.into_iter().flat_map(|p| p.split(sep)).collect();
    }
    parts.into_iter().map(str::trim).filter(|s| !s.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Pure helpers only: other tests read the global while they run in parallel.
    #[test]
    fn splits_on_semicolon_plus_chosen_extras_only() {
        assert_eq!(split_with("Rock/Pop; Jazz", &[]), ["Rock/Pop", "Jazz"]);
        let extra = pick(&["/".into(), ",".into(), "bogus".into()]);
        assert_eq!(extra, ["/", ","]);
        assert_eq!(split_with("Rock/Pop; Jazz, Latin", &extra), ["Rock", "Pop", "Jazz", "Latin"]);
    }
}
