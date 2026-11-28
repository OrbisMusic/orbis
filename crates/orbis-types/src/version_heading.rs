// Shared by `build.rs` (via `include!`) and `version.rs` so there is one changelog-heading rule.

/// Parses the text after `## ` in `## [X.Y.Z] - date` or `## vX.Y.Z date` into `(version, date)`.
fn parse_heading_version_date(rest: &str) -> Option<(String, String)> {
    let (raw_ver, tail) = if let Some(inner) = rest.strip_prefix('[') {
        let (v, after) = inner.split_once(']')?;
        (v, after)
    } else {
        let mut parts = rest.splitn(2, char::is_whitespace);
        (parts.next()?, parts.next().unwrap_or(""))
    };
    let ver = raw_ver.trim().trim_start_matches('v').to_string();
    if ver.split('.').count() < 2 || !ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    let date = tail.trim().trim_start_matches('-').trim().to_string();
    Some((ver, date))
}
