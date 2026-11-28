/// Normalizes a chord into canonical `ctrl-alt-shift-cmd-<key>` order (lowercase).
pub fn normalize_chord(chord: &str) -> Option<String> {
    let trimmed = chord.trim();
    let parts = split_chord_parts(trimmed)?;
    let (key_raw, mods_raw) = parts.split_last()?;
    let key = normalize_key_token(key_raw)?;

    let (mut ctrl, mut alt, mut shift, mut cmd) = (false, false, false, false);
    for m in mods_raw {
        match m.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "opt" | "option" => alt = true,
            "shift" => shift = true,
            "cmd" | "command" | "meta" | "super" | "platform" => cmd = true,
            _ => return None,
        }
    }

    let mut out: Vec<&str> = Vec::with_capacity(5);
    for (present, label) in [(ctrl, "ctrl"), (alt, "alt"), (shift, "shift"), (cmd, "cmd")] {
        if present {
            out.push(label);
        }
    }
    out.push(&key);
    Some(out.join("-"))
}

fn split_chord_parts(raw: &str) -> Option<Vec<&str>> {
    if raw.is_empty() {
        return None;
    }
    if raw == "-" || raw == "+" {
        return Some(vec![raw]);
    }
    for (suffix, key_tok) in [("--", "-"), ("+-", "-"), ("-+", "+"), ("++", "+")] {
        if let Some(prefix) = raw.strip_suffix(suffix) {
            if prefix.is_empty() {
                return None;
            }
            let mut v: Vec<&str> = prefix.split(['-', '+']).collect();
            v.push(key_tok);
            return Some(v);
        }
    }
    Some(raw.split(['-', '+']).collect())
}

fn normalize_key_token(raw: &str) -> Option<String> {
    let k = if raw == " " {
        "space".to_string()
    } else {
        raw.trim().to_ascii_lowercase()
    };
    (!k.is_empty()).then(|| match k.as_str() {
        "esc" => "escape".into(),
        "return" => "enter".into(),
        _ => k,
    })
}

/// Returns `true` if `chord` matches either un-rebindable safe-reset escape hatch
/// (`cmd-shift-r` or `ctrl-alt-shift-escape`).
pub fn is_escape_hatch(chord: &str) -> bool {
    matches!(
        normalize_chord(chord).as_deref(),
        Some("shift-cmd-r" | "ctrl-alt-shift-escape")
    )
}
