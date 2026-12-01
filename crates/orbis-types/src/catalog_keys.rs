use crate::Track;

fn is_placeholder_genre(raw: &str) -> bool {
    let low = raw.trim().to_lowercase();
    low.is_empty() || matches!(low.as_str(), "lossless" | "audio" | "unknown" | "other" | "misc" | "genre" | "none")
}

fn canonicalize_tag(raw: &str) -> String {
    let low = raw.trim().to_lowercase();
    match low.as_str() {
        "electronica" | "edm" | "techno" | "trance" | "dubstep" | "electronic" | "synthwave" => "Electronic".into(),
        "house" | "deep house" | "afro house" | "dance" | "dance / house" | "club" | "nu-disco" => "Dance / House".into(),
        "indie" | "alternative" | "indie rock" | "alt-rock" | "shoegaze" | "indie / alternative" => "Indie / Alternative".into(),
        "funk" | "disco" | "funk / disco" | "boogie" => "Funk / Disco".into(),
        "vocal" | "vocal jazz" | "a cappella" | "choral" | "standards" => "Vocal".into(),
        "lo-fi" | "lofi" | "chill" | "chillout" | "chillhop" | "downtempo" | "lo-fi / chill" => "Lo-Fi / Chill".into(),
        "punk" | "post-punk" | "hardcore" | "pop punk" => "Punk".into(),
        "holiday" | "christmas" | "xmas" | "seasonal" => "Holiday".into(),
        "comedy" | "spoken" | "spoken word" | "comedy / spoken" | "stand-up" => "Comedy / Spoken".into(),
        "children" | "children's" | "kids" | "lullaby" => "Children's".into(),
        "space ambient" | "ambient" | "drone" => "Ambient".into(),
        "hip-hop" | "hip hop" | "rap" | "trap" | "hip-hop / rap" => "Hip-Hop / Rap".into(),
        "pop" | "rock" | "pop/rock" | "pop / rock" | "ballad" => "Pop / Rock".into(),
        "r&b" | "rnb" | "soul" | "neo-soul" | "r&b / soul" => "R&B / Soul".into(),
        "classical" | "orchestral" | "chamber" | "baroque" | "opera" => "Classical".into(),
        "blues" => "Blues".into(),
        "jazz" | "bebop" | "bossa nova" => "Jazz".into(),
        "latin" | "salsa" | "reggaeton" | "samba" => "Latin".into(),
        "world" | "international" | "v-pop" | "k-pop" | "j-pop" | "vietnamese" => "International".into(),
        "soundtrack" | "score" | "ost" | "stage & screen" | "cinematic" => "Soundtrack".into(),
        "folk" | "acoustic" => "Folk".into(),
        "country" => "Country".into(),
        "reggae" | "dub" => "Reggae".into(),
        "new age" => "New Age".into(),
        "minimal" => "Minimal".into(),
        "avant-garde" | "experimental" => "Avant-Garde".into(),
        "metal" | "heavy metal" => "Metal".into(),
        _ => raw.trim().to_string(),
    }
}

fn infer_from_metadata(track: &Track) -> &'static str {
    let hay = format!("{} {} {}", track.title, track.artist, track.album).to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|k| hay.contains(k));
    if has(&["latin", "despacito", "lambada", "salsa", "samba", "reggaeton"]) {
        "Latin"
    } else if has(&["2pac", "tupac", "rap", "hip hop", "hip-hop", "boom bap", "trap"]) {
        "Hip-Hop / Rap"
    } else if has(&["violin", "quartet", "bond", "symphony", "concerto", "orchestra", "piano sonata", "classical"]) {
        "Classical"
    } else if has(&["blues", "bb king", "muddy waters"]) {
        "Blues"
    } else if has(&["jazz", "miles davis", "coltrane", "bill evans", "swing"]) {
        "Jazz"
    } else if has(&["house", "dance", "club", "nonstop", "dj.", "dj_", "groove", "afro house"]) {
        "Dance / House"
    } else if has(&["funk", "disco", "boogie"]) {
        "Funk / Disco"
    } else if has(&["lofi", "lo-fi", "chill", "study beats", "downtempo"]) {
        "Lo-Fi / Chill"
    } else if has(&["techno", "remix", "rmx", "edm", "elektronomia", "tonyz", "alan walker", "ncs", "ncn", "bass", "digidi"]) {
        "Electronic"
    } else if has(&["indie", "alternative", "shoegaze"]) {
        "Indie / Alternative"
    } else if has(&["punk", "hardcore"]) {
        "Punk"
    } else if has(&["christmas", "holiday", "jingle", "silent night"]) {
        "Holiday"
    } else if has(&["sự kiện", "su kien", "hội trường", "vinh danh", "bế mạc", "đại biểu", "event", "hùng tráng", "celebration", "opening", "soundtrack", "ost", "power team", "quốc ca", "quoc ca"]) {
        "Soundtrack"
    } else if has(&["quan họ", "quan ho", "hương sen", "mái tóc", "đồi cỏ non", "hòa bình", "hoa binh", "linedance", "금요동호회", "viet nam", "việt nam", "vn"]) {
        "International"
    } else if has(&["ambient", "meditation", "sleep"]) {
        "Ambient"
    } else {
        "Pop / Rock"
    }
}

/// Resolves a track to a genuine music genre, ignoring format placeholders like "Lossless".
pub fn resolve_track_genre(track: &Track) -> String {
    if !is_placeholder_genre(track.primary_genre()) {
        return canonicalize_tag(&track.genre);
    }
    infer_from_metadata(track).to_string()
}

/// Normalised artist grouping key.
pub fn artist_key(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() { "unknown artist".into() } else { trimmed.to_lowercase() }
}

/// Byte-wise comparable key equal in order to a per-char case-insensitive compare.
pub fn sort_key(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

/// `hay.to_lowercase().contains(needle_lower)` without allocating: filters run over every track per keystroke.
pub fn contains_ci(hay: &str, needle_lower: &str) -> bool {
    if hay.is_ascii() && needle_lower.is_ascii() {
        let n = needle_lower.as_bytes();
        return n.is_empty() || hay.as_bytes().windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
    }
    needle_lower.is_empty()
        || hay.char_indices().any(|(i, _)| {
            let mut h = hay[i..].chars().flat_map(char::to_lowercase);
            needle_lower.chars().all(|c| h.next() == Some(c))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk(title: &str, artist: &str, genre: &str) -> Track {
        Track {
            id: "local-1".into(),
            title: title.into(),
            album: "Local Library".into(),
            artist: artist.into(),
            genre: genre.into(),
            duration: 180.0,
            sample_rate: 48_000,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: PathBuf::from("a.flac"),
        }
    }

    #[test]
    fn resolves_real_genres_and_ignores_format_placeholders() {
        assert_eq!(resolve_track_genre(&mk("Elektronomia - Fire", "Elektronomia", "Lossless")), "Electronic");
        assert_eq!(resolve_track_genre(&mk("Afro House Night", "DJ Mix", "Lossless")), "Dance / House");
        assert_eq!(resolve_track_genre(&mk("Bond - Victory", "Bond Quartet", "Lossless")), "Classical");
        assert_eq!(resolve_track_genre(&mk("2PAC - All Eyes On Me", "Unknown", "Audio")), "Hip-Hop / Rap");
        assert_eq!(resolve_track_genre(&mk("Lambada Remix", "Kaoma", "")), "Latin");
        assert_eq!(resolve_track_genre(&mk("Stormy Monday", "Artist", "Blues")), "Blues");
        assert_eq!(resolve_track_genre(&mk("Dream Tape", "Artist", "Lo-Fi")), "Lo-Fi / Chill");
    }


    #[test]
    fn sort_key_orders_like_cmp_ci() {
        let cmp_ci = |a: &str, b: &str| a.chars().flat_map(char::to_lowercase).cmp(b.chars().flat_map(char::to_lowercase));
        let names = ["Đồi Cỏ Non", "đồi cỏ non", "Zeta", "alpha", "ΟΔΥΣΣΕΥΣ", "Ångström", "02 Freddie", "B"];
        for a in names { for b in names { assert_eq!(sort_key(a).cmp(&sort_key(b)), cmp_ci(a, b), "{a} vs {b}"); } }
    }
}
