fn char_to_single_byte(ch: char) -> Option<u8> {
    let code = ch as u32;
    if code <= 0xFF {
        return Some(code as u8);
    }
    match ch {
        '\u{20AC}' => Some(0x80),
        '\u{201A}' => Some(0x82),
        '\u{0192}' => Some(0x83),
        '\u{201E}' => Some(0x84),
        '\u{2026}' => Some(0x85),
        '\u{2020}' => Some(0x86),
        '\u{2021}' => Some(0x87),
        '\u{02C6}' => Some(0x88),
        '\u{2030}' => Some(0x89),
        '\u{0160}' => Some(0x8A),
        '\u{2039}' => Some(0x8B),
        '\u{0152}' => Some(0x8C),
        '\u{017D}' => Some(0x8E),
        '\u{2018}' => Some(0x91),
        '\u{2019}' => Some(0x92),
        '\u{201C}' => Some(0x93),
        '\u{201D}' => Some(0x94),
        '\u{2022}' => Some(0x95),
        '\u{2013}' => Some(0x96),
        '\u{2014}' => Some(0x97),
        '\u{02DC}' => Some(0x98),
        '\u{2122}' => Some(0x99),
        '\u{0161}' => Some(0x9A),
        '\u{203A}' => Some(0x9B),
        '\u{0153}' => Some(0x9C),
        '\u{017E}' => Some(0x9E),
        '\u{0178}' => Some(0x9F),
        _ => None,
    }
}

fn cp1258_byte_to_char(b: u8) -> Option<char> {
    if b < 0x80 {
        return Some(b as char);
    }
    Some(match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        0xC3 => 'Ă',
        0xCC => '\u{0300}',
        0xD0 => 'Đ',
        0xD2 => '\u{0309}',
        0xD5 => 'Ơ',
        0xDD => 'Ư',
        0xDE => '\u{0303}',
        0xE3 => 'ă',
        0xEC => '\u{0301}',
        0xF0 => 'đ',
        0xF2 => '\u{0323}',
        0xF5 => 'ơ',
        0xFD => 'ư',
        0xFE => '₫',
        0x81 | 0x8D | 0x8F | 0x90 | 0x9D | 0xA0..=0xFF => char::from_u32(u32::from(b))?,
        _ => return None,
    })
}

fn compose_vi_tone(base: char, tone: char) -> Option<char> {
    let idx = match tone {
        '\u{0300}' => 0,
        '\u{0301}' => 1,
        '\u{0309}' => 2,
        '\u{0303}' => 3,
        '\u{0323}' => 4,
        _ => return None,
    };
    const MAP: &[(char, [char; 5])] = &[
        ('a', ['à', 'á', 'ả', 'ã', 'ạ']),
        ('A', ['À', 'Á', 'Ả', 'Ã', 'Ạ']),
        ('ă', ['ằ', 'ắ', 'ẳ', 'ẵ', 'ặ']),
        ('Ă', ['Ằ', 'Ắ', 'Ẳ', 'Ẵ', 'Ặ']),
        ('â', ['ầ', 'ấ', 'ẩ', 'ẫ', 'ậ']),
        ('Â', ['Ầ', 'Ấ', 'Ẩ', 'Ẫ', 'Ậ']),
        ('e', ['è', 'é', 'ẻ', 'ẽ', 'ẹ']),
        ('E', ['È', 'É', 'Ẻ', 'Ẽ', 'Ẹ']),
        ('ê', ['ề', 'ế', 'ể', 'ễ', 'ệ']),
        ('Ê', ['Ề', 'Ế', 'Ể', 'Ễ', 'Ệ']),
        ('i', ['ì', 'í', 'ỉ', 'ĩ', 'ị']),
        ('I', ['Ì', 'Í', 'Ỉ', 'Ĩ', 'Ị']),
        ('o', ['ò', 'ó', 'ỏ', 'õ', 'ọ']),
        ('O', ['Ò', 'Ó', 'Ỏ', 'Õ', 'Ọ']),
        ('ô', ['ồ', 'ố', 'ổ', 'ỗ', 'ộ']),
        ('Ô', ['Ồ', 'Ố', 'Ổ', 'Ỗ', 'Ộ']),
        ('ơ', ['ờ', 'ớ', 'ở', 'ỡ', 'ợ']),
        ('Ơ', ['Ờ', 'Ớ', 'Ở', 'Ỡ', 'Ợ']),
        ('u', ['ù', 'ú', 'ủ', 'ũ', 'ụ']),
        ('U', ['Ù', 'Ú', 'Ủ', 'Ũ', 'Ụ']),
        ('ư', ['ừ', 'ứ', 'ử', 'ữ', 'ự']),
        ('Ư', ['Ừ', 'Ứ', 'Ử', 'Ữ', 'Ự']),
        ('y', ['ỳ', 'ý', 'ỷ', 'ỹ', 'ỵ']),
        ('Y', ['Ỳ', 'Ý', 'Ỷ', 'Ỹ', 'Ỵ']),
    ];
    MAP.iter().find(|(b, _)| *b == base).map(|(_, row)| row[idx])
}

pub fn normalize_vi_combining(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(prev) = out.chars().next_back()
            && let Some(composed) = compose_vi_tone(prev, ch)
        {
            out.pop();
            out.push(composed);
            continue;
        }
        out.push(ch);
    }
    out
}

pub fn fix_cp1258_mojibake(input: &str) -> String {
    if input.is_ascii() {
        return input.to_string();
    }
    let Some(bytes) = input.chars().map(char_to_single_byte).collect::<Option<Vec<u8>>>() else {
        return normalize_vi_combining(input);
    };
    if let Ok(utf8) = std::str::from_utf8(&bytes)
        && utf8 != input
        && utf8.chars().any(|c| c as u32 > 0x7F)
    {
        return normalize_vi_combining(utf8);
    }
    let has_cp1258_marker = bytes.iter().any(|b| matches!(b, 0xC3 | 0xCC | 0xD0 | 0xD2 | 0xD5 | 0xDD | 0xDE | 0xE3 | 0xEC | 0xF0 | 0xF2 | 0xF5 | 0xFD | 0xFE));
    if !has_cp1258_marker {
        return input.to_string();
    }
    let decoded: String = bytes.iter().filter_map(|&b| cp1258_byte_to_char(b)).collect();
    normalize_vi_combining(&decoded)
}
