use crate::tag_fields::FileTagSnapshot;
use orbis_types::{TagFieldId, Track};

pub fn eval_format_string(fmt: &str, snap: &FileTagSnapshot, tr: &Track) -> String {
    let mut chars = fmt.chars().peekable();
    eval_segment(&mut chars, None, snap, tr).0
}

fn eval_segment(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, stop: Option<char>, snap: &FileTagSnapshot, tr: &Track) -> (String, bool) {
    let mut out = String::new();
    let mut any_nonempty_var = false;
    while let Some(&c) = chars.peek() {
        if stop == Some(c) {
            chars.next();
            break;
        }
        match c {
            '[' => {
                chars.next();
                let (sub, has_val) = eval_segment(chars, Some(']'), snap, tr);
                if has_val {
                    out.push_str(&sub);
                    any_nonempty_var = true;
                }
            }
            '%' => {
                chars.next();
                let mut name = String::new();
                for ch in chars.by_ref() {
                    if ch == '%' {
                        break;
                    }
                    name.push(ch);
                }
                let val = resolve_var(&name, snap, tr);
                if !val.is_empty() {
                    any_nonempty_var = true;
                    out.push_str(&val);
                }
            }
            '$' => {
                chars.next();
                let mut fname = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch == '(' {
                        chars.next();
                        break;
                    }
                    fname.push(ch);
                    chars.next();
                }
                let args = parse_fn_args(chars, snap, tr);
                let val = eval_fn(&fname, &args);
                if !val.is_empty() {
                    any_nonempty_var = true;
                    out.push_str(&val);
                }
            }
            '\\' => {
                chars.next();
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            }
            _ => {
                chars.next();
                out.push(c);
            }
        }
    }
    (out, any_nonempty_var)
}

fn parse_fn_args(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, snap: &FileTagSnapshot, tr: &Track) -> Vec<String> {
    let mut raw_arg = String::new();
    let mut args = Vec::new();
    let mut depth = 1_usize;
    while let Some(c) = chars.next() {
        match c {
            '(' => {
                depth += 1;
                raw_arg.push(c);
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    args.push(eval_format_string(&raw_arg, snap, tr));
                    break;
                }
                raw_arg.push(c);
            }
            ',' if depth == 1 => {
                args.push(eval_format_string(&raw_arg, snap, tr));
                raw_arg.clear();
            }
            _ => raw_arg.push(c),
        }
    }
    args
}

fn eval_fn(name: &str, args: &[String]) -> String {
    let a0 = args.first().map_or("", String::as_str);
    match name.to_ascii_lowercase().as_str() {
        "lower" => a0.to_lowercase(),
        "upper" => a0.to_uppercase(),
        "trim" => a0.trim().to_string(),
        "caps" | "caps2" => crate::tag_actions::to_title_case(a0),
        "num" => {
            let n: usize = args.get(1).and_then(|w| w.trim().parse().ok()).unwrap_or(2).min(16);
            match a0.trim().parse::<u64>() {
                Ok(v) => format!("{v:0>n$}"),
                Err(_) => a0.to_string(),
            }
        }
        "replace" => {
            let from = args.get(1).map_or("", String::as_str);
            let to = args.get(2).map_or("", String::as_str);
            if from.is_empty() { a0.to_string() } else { a0.replace(from, to) }
        }
        "if" => {
            let branch = if !a0.trim().is_empty() { 1 } else { 2 };
            args.get(branch).cloned().unwrap_or_default()
        }
        _ => a0.to_string(),
    }
}

pub(crate) fn field_var_name(name: &str) -> Option<TagFieldId> {
    match name.trim().to_ascii_lowercase().as_str() {
        "title" => Some(TagFieldId::Title),
        "artist" => Some(TagFieldId::Artist),
        "albumartist" | "album artist" | "album_artist" => Some(TagFieldId::AlbumArtist),
        "album" => Some(TagFieldId::Album),
        "genre" => Some(TagFieldId::Genre),
        "year" | "date" => Some(TagFieldId::Year),
        "track" | "tracknumber" => Some(TagFieldId::TrackNumber),
        "totaltracks" | "tracktotal" => Some(TagFieldId::TrackTotal),
        "disc" | "discnumber" => Some(TagFieldId::DiscNumber),
        "totaldiscs" | "disctotal" => Some(TagFieldId::DiscTotal),
        "comment" => Some(TagFieldId::Comment),
        "lyrics" => Some(TagFieldId::Lyrics),
        "composer" => Some(TagFieldId::Composer),
        "conductor" => Some(TagFieldId::Conductor),
        "work" => Some(TagFieldId::Work),
        "movement" | "movementname" => Some(TagFieldId::Movement),
        "movementnumber" => Some(TagFieldId::MovementNumber),
        "label" | "publisher" | "organization" => Some(TagFieldId::Label),
        "catalognumber" | "catalog" => Some(TagFieldId::CatalogNumber),
        "producer" => Some(TagFieldId::Producer),
        "engineer" => Some(TagFieldId::Engineer),
        "mastering" => Some(TagFieldId::Mastering),
        "soloist" => Some(TagFieldId::Soloist),
        "orchestra" => Some(TagFieldId::Orchestra),
        "isrc" => Some(TagFieldId::Isrc),
        "barcode" => Some(TagFieldId::Barcode),
        _ => None,
    }
}

fn resolve_var(name: &str, snap: &FileTagSnapshot, tr: &Track) -> String {
    match name.trim().to_ascii_lowercase().as_str() {
        "_filename" => tr.audio_path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string(),
        "_directory" => tr.audio_path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("").to_string(),
        other => {
            if let Some(fid) = field_var_name(other) {
                return snap.fields.get(&fid).cloned().unwrap_or_else(|| crate::tag_actions::fallback_track_field(tr, fid));
            }
            snap.extended.get(&other.to_uppercase()).cloned().unwrap_or_default()
        }
    }
}
