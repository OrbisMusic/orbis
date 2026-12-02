pub const APP_VERSION: &str = env!("ORBIS_APP_VERSION");
pub const CHANGELOG_MD: &str = include_str!("../../../CHANGELOG.md");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    pub body: String,
}

/// Parses all `## [version] - date` (or `## vX.Y.Z`) sections from a Keep-a-Changelog markdown file.
pub fn parse_changelog_entries(md: &str) -> Vec<ChangelogEntry> {
    let mut entries = Vec::new();
    let mut cur_ver: Option<(String, String, Vec<String>)> = None;

    for line in md.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("## ") {
            if let Some((ver, date, lines)) = cur_ver.take() {
                entries.push(ChangelogEntry { version: ver, date, body: lines.join("\n").trim().to_string() });
            }
            if let Some((ver, date)) = parse_heading_version_date(rest) {
                cur_ver = Some((ver, date, Vec::new()));
            }
        } else if let Some((_, _, ref mut lines)) = cur_ver {
            lines.push(line.to_string());
        }
    }
    if let Some((ver, date, lines)) = cur_ver {
        entries.push(ChangelogEntry { version: ver, date, body: lines.join("\n").trim().to_string() });
    }
    entries
}

pub fn parse_latest_version_from_changelog(md: &str) -> Option<(String, String)> {
    parse_changelog_entries(md).into_iter().next().map(|e| (e.version, e.body))
}

include!("version_heading.rs");

/// Returns true when `candidate` is strictly newer than `current` (semver major.minor.patch; a pre-release sorts below its release).
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    parse_semver_tuple(candidate) > parse_semver_tuple(current)
}

/// shortcut: pre-releases of the same version compare equal (rc.1 == rc.2); compare identifiers if we ever ship several rcs.
fn parse_semver_tuple(raw: &str) -> (u64, u64, u64, bool) {
    let core = raw.trim().trim_start_matches('v').split('+').next().unwrap_or("");
    let (nums_part, is_release) = match core.split_once('-') {
        Some((n, _)) => (n, false),
        None => (core, true),
    };
    let mut nums = nums_part.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
    (nums.next().unwrap_or(0), nums.next().unwrap_or(0), nums.next().unwrap_or(0), is_release)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changelog_parser_and_semver_comparison_work() {
        assert!(!APP_VERSION.is_empty());
        let sample = "# Changelog\n\n## [0.2.0] - 2026-12-01\n- New menu\n\n## [0.1.0] - 2026-11-28\n- Init\n";
        let entries = parse_changelog_entries(sample);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].version, "0.2.0");
        assert_eq!(entries[0].date, "2026-12-01");
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(is_newer_version("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.0-rc.1"));
        assert!(is_newer_version("0.9.0", "0.10.0"));
        assert!(is_newer_version("1.0.0-rc.1", "1.0.1-rc.1"));
    }
}
