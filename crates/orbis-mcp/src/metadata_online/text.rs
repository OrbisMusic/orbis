use orbis_types::MetadataCredit;
use serde_json::Value;

/// Lower-case alphanumerics with bracketed parts and " - Remastered"-style suffixes removed.
pub fn norm(s: &str) -> String {
    let s = strip_track_prefix(s);
    let base = s.split(" - ").next().unwrap_or(s);
    let mut out = String::new();
    let mut depth = 0_i32;
    for c in base.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase().map(fold_accent)),
            _ => {}
        }
    }
    out
}

/// "03 - Title" / "1-03 Title" / "03 Title" -> "Title": a track number, not "Title - 2011 Remaster", so it goes before the suffix cut.
pub(crate) fn strip_track_prefix(s: &str) -> &str {
    let lead = |x: &str| x.chars().take_while(char::is_ascii_digit).count();
    let t = s.trim_start();
    let digits = lead(t);
    if !(1..=3).contains(&digits) {
        return s;
    }
    if let Some(after) = t[digits..].strip_prefix('-') {
        let d2 = lead(after);
        if (1..=3).contains(&d2) && after[d2..].starts_with(' ') {
            return after[d2..].trim_start();
        }
    }
    if digits == 2 && t.starts_with('0') && t[digits..].starts_with(' ') && !t[digits..].trim_start().starts_with(['-', '.', '_']) {
        return t[digits..].trim_start();
    }
    t[digits..].trim_start().strip_prefix(['-', '.', '_']).map_or(s, str::trim_start)
}

/// Base letter of an accented lowercase letter, so "Tìm Em Là Của Anh" matches an unaccented "Tim Em La Cua Anh".
fn fold_accent(c: char) -> char {
    const GROUPS: [(&str, char); 8] = [
        ("àáạảãâầấậẩẫăằắặẳẵäåā", 'a'),
        ("èéẹẻẽêềếệểễëē", 'e'),
        ("ìíịỉĩïîī", 'i'),
        ("òóọỏõôồốộổỗơờớợởỡöøō", 'o'),
        ("ùúụủũưừứựửữüûū", 'u'),
        ("ỳýỵỷỹÿ", 'y'),
        ("đ", 'd'),
        ("ñ", 'n'),
    ];
    if c.is_ascii() {
        return c;
    }
    GROUPS.iter().find(|(set, _)| set.contains(c)).map_or(c, |&(_, base)| base)
}

/// The words of a text, lower-case and without accents.
pub(crate) fn words(s: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for c in s.chars() {
        if c.is_alphanumeric() {
            if let Some(w) = out.last_mut() {
                w.extend(c.to_lowercase().map(fold_accent));
            }
        } else if !('\u{300}'..='\u{36F}').contains(&c) {
            // A combining accent belongs to the letter before it.
            out.push(String::new());
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

/// 2 = same, 1 = one contains the other, 0 = different.
pub(crate) fn similarity(a: &str, b: &str) -> u8 {
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() {
        0
    } else if a == b {
        2
    } else if a.len().min(b.len()) >= 3 && (a.contains(&b) || b.contains(&a)) {
        1
    } else {
        0
    }
}

/// Strips characters that would change a Lucene query's meaning in MusicBrainz search.
pub(super) fn mb_term(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '"' | '\\')).collect()
}

pub(super) fn str_at<'a>(v: &'a Value, ptr: &str) -> Option<&'a str> {
    v.pointer(ptr).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

pub(super) fn u16_at(v: &Value, ptr: &str) -> Option<u16> {
    v.pointer(ptr).and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok())).and_then(|n| u16::try_from(n).ok())
}

pub(super) fn year_at(v: &Value, ptr: &str) -> Option<u16> {
    str_at(v, ptr).and_then(|d| d.get(..4)?.parse().ok())
}

/// Artist credits from one MusicBrainz `relations` array (release or recording), deduped.
pub(super) fn mb_relation_credits(rels: Option<&Value>) -> Vec<MetadataCredit> {
    let mut out: Vec<MetadataCredit> = Vec::new();
    for r in rels.and_then(Value::as_array).into_iter().flatten() {
        let (Some(name), Some(kind)) = (str_at(r, "/artist/name"), str_at(r, "/type")) else { continue };
        let attrs: Vec<&str> = r
            .get("attributes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|a| !matches!(*a, "guest" | "additional" | "solo" | "minor"))
            .collect();
        let (role, instrument) = match kind {
            "instrument" | "vocal" => ("performer", Some(attrs.join(", ")).filter(|s| !s.is_empty()).or_else(|| (kind == "vocal").then(|| "vocals".into()))),
            other => (other, None),
        };
        if out.len() >= 40 {
            break;
        }
        if !out.iter().any(|c| c.name.eq_ignore_ascii_case(name) && c.role == role && c.instrument == instrument) {
            out.push(MetadataCredit { name: name.to_string(), role: role.to_string(), instrument });
        }
    }
    out
}

pub(super) fn itunes_big_artwork(url: &str) -> String {
    // artworkUrl100 ends in `/100x100bb.jpg`; the CDN renders any size on request.
    url.replace("100x100bb", "1400x1400bb")
}

pub(super) fn mb_credit_name(v: &Value) -> String {
    v.get("artist-credit")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|c| format!("{}{}", str_at(c, "/name").unwrap_or(""), c.get("joinphrase").and_then(Value::as_str).unwrap_or(""))).collect())
        .unwrap_or_default()
}
