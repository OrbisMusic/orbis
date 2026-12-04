use crate::format_string::field_var_name;
use crate::{Error, Result};
use orbis_types::{TagFormPatch, extract_pattern_vars};
use std::path::Path;

pub fn extract_filename_to_tag(audio_path: &Path, pattern: &str) -> Result<TagFormPatch> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return Err(Error::InvalidFieldValue("pattern", "pattern cannot be empty".into()));
    }
    let pat_segs: Vec<&str> = pat.split('/').collect();
    let stem = audio_path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| Error::NotRegularFile(audio_path.to_path_buf()))?;
    let mut dirs: Vec<&str> = Vec::new();
    let mut cur = audio_path.parent();
    while dirs.len() + 1 < pat_segs.len() {
        let Some(p) = cur else { break };
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            dirs.push(name);
        }
        cur = p.parent();
    }
    if dirs.len() + 1 != pat_segs.len() {
        return Err(Error::InvalidFieldValue("pattern", "not enough parent directories".into()));
    }
    dirs.reverse();
    dirs.push(stem);
    let mut patch = TagFormPatch::default();
    for (seg, pat_seg) in dirs.into_iter().zip(pat_segs) {
        let Some(caps) = extract_pattern_vars(seg, pat_seg) else {
            return Ok(TagFormPatch::default());
        };
        for (name, val) in caps {
            if !name.eq_ignore_ascii_case("dummy")
                && let Some(fid) = field_var_name(name)
            {
                patch.set(fid, val.trim().to_string());
            }
        }
    }
    Ok(patch)
}
