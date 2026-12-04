use crate::format_string::field_var_name;
use crate::{Error, Result};
use orbis_types::TagFormPatch;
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
        if !match_segment_into(seg, pat_seg, &mut patch) {
            return Ok(TagFormPatch::default());
        }
    }
    Ok(patch)
}

#[derive(Debug)]
enum PatTok<'a> {
    Var(&'a str),
    Lit(&'a str),
}

fn match_segment_into(input: &str, pat: &str, patch: &mut TagFormPatch) -> bool {
    let toks = tokenize_pat(pat);
    let Some(caps) = match_tokens(input, &toks) else { return false };
    for (name, val) in caps {
        if !name.eq_ignore_ascii_case("dummy")
            && let Some(fid) = field_var_name(name)
        {
            patch.set(fid, val.trim().to_string());
        }
    }
    true
}

fn tokenize_pat(mut pat: &str) -> Vec<PatTok<'_>> {
    let mut toks = Vec::new();
    while let Some(s) = pat.find('%') {
        if s > 0 {
            toks.push(PatTok::Lit(&pat[..s]));
        }
        let rest = &pat[s + 1..];
        let Some(e) = rest.find('%') else {
            toks.push(PatTok::Lit(&pat[s..]));
            return toks;
        };
        toks.push(PatTok::Var(&rest[..e]));
        pat = &rest[e + 1..];
    }
    if !pat.is_empty() {
        toks.push(PatTok::Lit(pat));
    }
    toks
}

fn match_tokens<'a>(input: &'a str, toks: &[PatTok<'a>]) -> Option<Vec<(&'a str, &'a str)>> {
    match toks.split_first() {
        None => input.is_empty().then(Vec::new),
        Some((PatTok::Lit(lit), rest)) => input.strip_prefix(lit).and_then(|tail| match_tokens(tail, rest)),
        Some((PatTok::Var(name), [])) => Some(vec![(*name, input)]),
        Some((PatTok::Var(name), [PatTok::Lit(delim), ..])) => {
            for (idx, _) in input.match_indices(delim) {
                if let Some(mut tail_caps) = match_tokens(&input[idx..], &toks[1..]) {
                    tail_caps.insert(0, (*name, &input[..idx]));
                    return Some(tail_caps);
                }
            }
            None
        }
        Some((PatTok::Var(_), [PatTok::Var(_), ..])) => None,
    }
}
