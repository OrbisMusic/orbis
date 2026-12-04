use crate::format_string::eval_format_string;
use crate::tag_actions_cp1258::fix_cp1258_mojibake;
use crate::tag_fields::FileTagSnapshot;
use orbis_types::{AutoNumberPlan, CaseMode, FieldEdit, TagAction, TagFieldId, TagFormPatch, Track};
use std::collections::BTreeMap;

pub(crate) fn fallback_track_field(tr: &Track, f: TagFieldId) -> String {
    match f {
        TagFieldId::Title => tr.title.clone(),
        TagFieldId::Artist => tr.artist.clone(),
        TagFieldId::Album => tr.album.clone(),
        TagFieldId::Genre => tr.genre.clone(),
        _ => String::new(),
    }
}

pub fn apply_actions_to_snapshot(snap: &FileTagSnapshot, tr: &Track, actions: &[TagAction]) -> TagFormPatch {
    let mut cur = snap.clone();
    let initial: BTreeMap<TagFieldId, String> = snap.fields.clone();
    for action in actions {
        run_action(&mut cur, tr, action);
    }
    let mut patch = TagFormPatch::default();
    for fid in TagFieldId::ALL {
        match (initial.get(&fid), cur.fields.get(&fid)) {
            (None, None) => {}
            (Some(a), Some(b)) if a == b => {}
            (Some(_), None) => patch.clear(fid),
            (_, Some(b)) => patch.set(fid, b.clone()),
        }
    }
    patch
}

fn run_action(snap: &mut FileTagSnapshot, tr: &Track, action: &TagAction) {
    match action {
        TagAction::Replace { fields, from, to, case_sensitive } if !from.is_empty() => {
            for &f in fields {
                edit_existing(snap, f, |s| replace_text(&s, from, to, *case_sensitive));
            }
        }
        TagAction::CaseConversion { fields, mode } => {
            for &f in fields {
                edit_existing(snap, f, |s| convert_case(&s, *mode));
            }
        }
        TagAction::FormatValue { target, format } => {
            let v = eval_format_string(format, snap, tr);
            if v.trim().is_empty() {
                snap.fields.remove(target);
            } else {
                snap.fields.insert(*target, v);
            }
        }
        TagAction::TrimWhitespace { fields } => {
            for &f in fields {
                edit_existing(snap, f, |s| s.trim().to_string());
            }
        }
        TagAction::SplitFieldBySeparator { field, separator } if !separator.is_empty() => {
            edit_existing(snap, *field, |s| {
                s.split(separator.as_str()).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("; ")
            });
        }
        TagAction::MergeDuplicateTags { fields, separator } => {
            let sep = if separator.is_empty() { "; " } else { separator.as_str() };
            for &f in fields {
                edit_existing(snap, f, |s| dedup_joined(&s, sep));
            }
        }
        TagAction::RemoveFields { fields } => {
            for f in fields {
                snap.fields.remove(f);
            }
        }
        TagAction::RemoveDuplicateSpaces { fields } => {
            for &f in fields {
                edit_existing(snap, f, |s| s.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
            }
        }
        TagAction::StripTrackPrefixes { fields } => {
            for &f in fields {
                edit_existing(snap, f, |s| strip_track_prefix(&s));
            }
        }
        TagAction::FixVietnameseMojibake { fields } => {
            for &f in fields {
                edit_existing(snap, f, |s| fix_cp1258_mojibake(&s));
            }
        }
        TagAction::Replace { .. } | TagAction::SplitFieldBySeparator { .. } => {}
    }
}

fn edit_existing(snap: &mut FileTagSnapshot, field: TagFieldId, op: impl FnOnce(String) -> String) {
    if let Some(cur) = snap.fields.get(&field).cloned() {
        let next = op(cur);
        if next.is_empty() {
            snap.fields.remove(&field);
        } else {
            snap.fields.insert(field, next);
        }
    }
}

pub fn compute_autonumber_patch(snap: &FileTagSnapshot, seq_in_disc: u32, disc_total: Option<u32>, plan: &AutoNumberPlan) -> TagFormPatch {
    let mut patch = TagFormPatch::default();
    let w = (plan.pad_width as usize).clamp(1, 4);
    let num_str = format!("{seq_in_disc:0>w$}");
    if snap.fields.get(&TagFieldId::TrackNumber).map(String::as_str) != Some(num_str.as_str()) {
        patch.fields.insert(TagFieldId::TrackNumber, FieldEdit::Set(num_str));
    }
    if plan.write_total
        && let Some(tot) = disc_total
    {
        let tot_str = format!("{tot:0>w$}");
        if snap.fields.get(&TagFieldId::TrackTotal).map(String::as_str) != Some(tot_str.as_str()) {
            patch.fields.insert(TagFieldId::TrackTotal, FieldEdit::Set(tot_str));
        }
    }
    if let Some(d) = plan.target_disc {
        let ds = d.to_string();
        if snap.fields.get(&TagFieldId::DiscNumber).map(String::as_str) != Some(ds.as_str()) {
            patch.fields.insert(TagFieldId::DiscNumber, FieldEdit::Set(ds));
        }
    }
    patch
}

pub(crate) fn to_title_case(s: &str) -> String {
    const MINOR: &[&str] = &["a", "an", "and", "as", "at", "but", "by", "for", "in", "nor", "of", "on", "or", "the", "to", "vs"];
    let words: Vec<&str> = s.split_whitespace().collect();
    let last = words.len().saturating_sub(1);
    words
        .into_iter()
        .enumerate()
        .map(|(i, w)| {
            let low = w.to_lowercase();
            if i > 0 && i < last && MINOR.contains(&low.as_str()) { low } else { cap_first(&low) }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn convert_case(s: &str, mode: CaseMode) -> String {
    match mode {
        CaseMode::TitleCase => to_title_case(s),
        CaseMode::Upper => s.to_uppercase(),
        CaseMode::Lower => s.to_lowercase(),
        CaseMode::SentenceCase => cap_first(&s.to_lowercase()),
    }
}

fn cap_first(w: &str) -> String {
    let mut chars = w.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn replace_text(s: &str, from: &str, to: &str, case_sensitive: bool) -> String {
    if from.is_empty() {
        return s.to_string();
    }
    if case_sensitive {
        return s.replace(from, to);
    }
    let from_chars: Vec<String> = from.chars().map(|c| c.to_lowercase().collect()).collect();
    let s_chars: Vec<(usize, String)> = s.char_indices().map(|(idx, c)| (idx, c.to_lowercase().collect())).collect();
    if from_chars.is_empty() || s_chars.len() < from_chars.len() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut byte_pos = 0_usize;
    let mut i = 0_usize;
    while i + from_chars.len() <= s_chars.len() {
        if (0..from_chars.len()).all(|k| s_chars[i + k].1 == from_chars[k]) {
            out.push_str(&s[byte_pos..s_chars[i].0]);
            out.push_str(to);
            byte_pos = s_chars.get(i + from_chars.len()).map_or(s.len(), |(b, _)| *b);
            i += from_chars.len();
        } else {
            i += 1;
        }
    }
    out.push_str(&s[byte_pos..]);
    out
}

fn dedup_joined(s: &str, sep: &str) -> String {
    let mut seen = Vec::<String>::new();
    for part in s.split([';', '|', ',']).map(str::trim).filter(|p| !p.is_empty()) {
        if !seen.iter().any(|x| x.eq_ignore_ascii_case(part)) {
            seen.push(part.to_string());
        }
    }
    seen.join(sep)
}

fn strip_track_prefix(s: &str) -> String {
    let bytes = s.trim_start().as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 || i > 3 {
        return s.to_string();
    }
    let rest = &s.trim_start()[i..];
    for sep in [" - ", ". ", " – ", "- ", "."] {
        if let Some(clean) = rest.strip_prefix(sep) {
            return clean.trim_start().to_string();
        }
    }
    s.to_string()
}
