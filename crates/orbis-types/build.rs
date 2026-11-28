use std::fs;

include!("src/version_heading.rs");

fn extract_top_version(md: &str) -> Option<String> {
    md.lines().find_map(|l| l.trim().strip_prefix("## ").and_then(parse_heading_version_date)).map(|(v, _)| v)
}

fn main() {
    println!("cargo:rerun-if-changed=../../CHANGELOG.md");
    println!("cargo:rerun-if-changed=src/version_heading.rs");
    let ver = fs::read_to_string("../../CHANGELOG.md").ok()
        .and_then(|raw| extract_top_version(&raw))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=ORBIS_APP_VERSION={ver}");
}
