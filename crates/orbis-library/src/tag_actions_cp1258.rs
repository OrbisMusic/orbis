const CP1252_HIGH: [Option<u8>; 128] = [
    Some(0x80), None, Some(0x82), Some(0x83), Some(0x84), Some(0x85), Some(0x86), Some(0x87),
    Some(0x88), Some(0x89), Some(0x8A), Some(0x8B), Some(0x8C), None, Some(0x8E), None,
    None, Some(0x91), Some(0x92), Some(0x93), Some(0x94), Some(0x95), Some(0x96), Some(0x97),
    Some(0x98), Some(0x99), Some(0x9A), Some(0x9B), Some(0x9C), None, Some(0x9E), Some(0x9F),
    Some(0xA0), Some(0xA1), Some(0xA2), Some(0xA3), Some(0xA4), Some(0xA5), Some(0xA6), Some(0xA7),
    Some(0xA8), Some(0xA9), Some(0xAA), Some(0xAB), Some(0xAC), Some(0xAD), Some(0xAE), Some(0xAF),
    Some(0xB0), Some(0xB1), Some(0xB2), Some(0xB3), Some(0xB4), Some(0xB5), Some(0xB6), Some(0xB7),
    Some(0xB8), Some(0xB9), Some(0xBA), Some(0xBB), Some(0xBC), Some(0xBD), Some(0xBE), Some(0xBF),
    Some(0xC0), Some(0xC1), Some(0xC2), Some(0xC3), Some(0xC4), Some(0xC5), Some(0xC6), Some(0xC7),
    Some(0xC8), Some(0xC9), Some(0xCA), Some(0xCB), Some(0xCC), Some(0xCD), Some(0xCE), Some(0xCF),
    Some(0xD0), Some(0xD1), Some(0xD2), Some(0xD3), Some(0xD4), Some(0xD5), Some(0xD6), Some(0xD7),
    Some(0xD8), Some(0xD9), Some(0xDA), Some(0xDB), Some(0xDC), Some(0xDD), Some(0xDE), Some(0xDF),
    Some(0xE0), Some(0xE1), Some(0xE2), Some(0xE3), Some(0xE4), Some(0xE5), Some(0xE6), Some(0xE7),
    Some(0xE8), Some(0xE9), Some(0xEA), Some(0xEB), Some(0xEC), Some(0xED), Some(0xEE), Some(0xEF),
    Some(0xF0), Some(0xF1), Some(0xF2), Some(0xF3), Some(0xF4), Some(0xF5), Some(0xF6), Some(0xF7),
    Some(0xF8), Some(0xF9), Some(0xFA), Some(0xFB), Some(0xFC), Some(0xFD), Some(0xFE), Some(0xFF),
];

fn char_to_single_byte(ch: char) -> Option<u8> {
    let code = ch as u32;
    if code <= 0x7F {
        return Some(code as u8);
    }
    if (0x80..=0xFF).contains(&code) {
        return CP1252_HIGH[(code - 0x80) as usize].or(Some(code as u8));
    }
    match ch {
        '\u{20AC}' => Some(0x80), '\u{201A}' => Some(0x82), '\u{0192}' => Some(0x83), '\u{201E}' => Some(0x84),
        '\u{2026}' => Some(0x85), '\u{2020}' => Some(0x86), '\u{2021}' => Some(0x87), '\u{02C6}' => Some(0x88),
        '\u{2030}' => Some(0x89), '\u{0160}' => Some(0x8A), '\u{2039}' => Some(0x8B), '\u{0152}' => Some(0x8C),
        '\u{017D}' => Some(0x8E), '\u{2018}' => Some(0x91), '\u{2019}' => Some(0x92), '\u{201C}' => Some(0x93),
        '\u{201D}' => Some(0x94), '\u{2022}' => Some(0x95), '\u{2013}' => Some(0x96), '\u{2014}' => Some(0x97),
        '\u{02DC}' => Some(0x98), '\u{2122}' => Some(0x99), '\u{0161}' => Some(0x9A), '\u{203A}' => Some(0x9B),
        '\u{0153}' => Some(0x9C), '\u{017E}' => Some(0x9E), '\u{0178}' => Some(0x9F),
        _ => None,
    }
}

fn cp1258_byte_to_char(b: u8) -> Option<char> {
    if b < 0x80 {
        return Some(b as char);
    }
    Some(match b {
        0x80 => '\u{20AC}', 0x82 => '\u{201A}', 0x83 => '\u{0192}', 0x84 => '\u{201E}', 0x85 => '\u{2026}',
        0x86 => '\u{2020}', 0x87 => '\u{2021}', 0x88 => '\u{02C6}', 0x89 => '\u{2030}', 0x8A => '\u{0160}',
        0x8B => '\u{2039}', 0x8C => '\u{0152}', 0x8E => '\u{017D}', 0x91 => '\u{2018}', 0x92 => '\u{2019}',
        0x93 => '\u{201C}', 0x94 => '\u{201D}', 0x95 => '\u{2022}', 0x96 => '\u{2013}', 0x97 => '\u{2014}',
        0x98 => '\u{02DC}', 0x99 => '\u{2122}', 0x9A => '\u{0161}', 0x9B => '\u{203A}', 0x9C => '\u{0153}',
        0x9E => '\u{017E}', 0x9F => '\u{0178}',
        0xC3 => 'Ă', 0xCC => '\u{0300}', 0xD0 => 'Đ', 0xD2 => '\u{0309}', 0xD5 => 'Ơ',
        0xDD => 'Ư', 0xDE => '\u{0303}',
        0xE3 => 'ă', 0xEC => '\u{0301}', 0xF0 => 'đ', 0xF2 => '\u{0323}', 0xF5 => 'ơ',
        0xFD => 'ư', 0xFE => '₫',
        0x81 | 0x8D | 0x8F | 0x90 | 0x9D | 0xA0..=0xFF => char::from_u32(u32::from(b))?,
        _ => return None,
    })
}

fn compose_vi_tone(base: char, tone: char) -> Option<char> {
    let idx = match tone {
        '\u{0300}' => 0, '\u{0301}' => 1, '\u{0309}' => 2, '\u{0303}' => 3, '\u{0323}' => 4,
        _ => return None,
    };
    const MAP: &[(char, [char; 5])] = &[
        ('a', ['à', 'á', 'ả', 'ã', 'ạ']), ('A', ['À', 'Á', 'Ả', 'Ã', 'Ạ']),
        ('ă', ['ằ', 'ắ', 'ẳ', 'ẵ', 'ặ']), ('Ă', ['Ằ', 'Ắ', 'Ẳ', 'Ẵ', 'Ặ']),
        ('â', ['ầ', 'ấ', 'ẩ', 'ẫ', 'ậ']), ('Â', ['Ầ', 'Ấ', 'Ẩ', 'Ẫ', 'Ậ']),
        ('e', ['è', 'é', 'ẻ', 'ẽ', 'ẹ']), ('E', ['È', 'É', 'Ẻ', 'Ẽ', 'Ẹ']),
        ('ê', ['ề', 'ế', 'ể', 'ễ', 'ệ']), ('Ê', ['Ề', 'Ế', 'Ể', 'Ễ', 'Ệ']),
        ('i', ['ì', 'í', 'ỉ', 'ĩ', 'ị']), ('I', ['Ì', 'Í', 'Ỉ', 'Ĩ', 'Ị']),
        ('o', ['ò', 'ó', 'ỏ', 'õ', 'ọ']), ('O', ['Ò', 'Ó', 'Ỏ', 'Õ', 'Ọ']),
        ('ô', ['ồ', 'ố', 'ổ', 'ỗ', 'ộ']), ('Ô', ['Ồ', 'Ố', 'Ổ', 'Ỗ', 'Ộ']),
        ('ơ', ['ờ', 'ớ', 'ở', 'ỡ', 'ợ']), ('Ơ', ['Ờ', 'Ớ', 'Ở', 'Ỡ', 'Ợ']),
        ('u', ['ù', 'ú', 'ủ', 'ũ', 'ụ']), ('U', ['Ù', 'Ú', 'Ủ', 'Ũ', 'Ụ']),
        ('ư', ['ừ', 'ứ', 'ử', 'ữ', 'ự']), ('Ư', ['Ừ', 'Ứ', 'Ử', 'Ữ', 'Ự']),
        ('y', ['ỳ', 'ý', 'ỷ', 'ỹ', 'ỵ']), ('Y', ['Ỳ', 'Ý', 'Ỷ', 'Ỹ', 'Ỵ']),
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
