use std::fs;
use std::path::Path;

fn extract_top_version(md: &str) -> String {
    for line in md.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("## ") else { continue };
        let token = if let Some(inner) = rest.strip_prefix('[') {
            inner.split(']').next().unwrap_or("")
        } else {
            rest.split_whitespace().next().unwrap_or("")
        };
        let clean = token.trim().trim_start_matches('v');
        if clean.split('.').count() >= 2 && clean.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return clean.to_string();
        }
    }
    env!("CARGO_PKG_VERSION").to_string()
}

fn main() {
    let changelog_path = Path::new("../../CHANGELOG.md");
    println!("cargo:rerun-if-changed=../../CHANGELOG.md");
    let ver = fs::read_to_string(changelog_path)
        .map(|raw| extract_top_version(&raw))
        .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=ORBIS_APP_VERSION={ver}");
}
