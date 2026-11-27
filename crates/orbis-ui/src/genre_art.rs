//! Bundled editorial photography assets for canonical music genres.

/// Maps a genre display name (case-insensitively) to its embedded OrbisAssets path.
pub fn genre_asset_path(genre_name: &str) -> Option<&'static str> {
    match genre_name.trim().to_ascii_lowercase().as_str() {
        "electronic" => Some("genres/electronic.jpg"),
        "classical" => Some("genres/classical.jpg"),
        "blues" => Some("genres/blues.jpg"),
        "jazz" => Some("genres/jazz.jpg"),
        "pop / rock" | "pop/rock" => Some("genres/pop-rock.jpg"),
        "hip-hop / rap" | "hip-hop" | "rap" => Some("genres/hip-hop.jpg"),
        "latin" => Some("genres/latin.jpg"),
        "international" => Some("genres/international.jpg"),
        "soundtrack" => Some("genres/soundtrack.jpg"),
        "ambient" => Some("genres/ambient.jpg"),
        "avant-garde" => Some("genres/avant-garde.jpg"),
        "folk" => Some("genres/folk.jpg"),
        "country" => Some("genres/country.jpg"),
        "r&b / soul" | "r&b" | "soul" => Some("genres/rnb-soul.jpg"),
        "reggae" => Some("genres/reggae.jpg"),
        "new age" => Some("genres/new-age.jpg"),
        "minimal" => Some("genres/minimal.jpg"),
        "metal" => Some("genres/metal.jpg"),
        _ => None,
    }
}

/// Returns embedded JPEG bytes for a bundled genre asset path.
pub fn genre_bytes(path: &str) -> Option<&'static [u8]> {
    match path {
        "genres/electronic.jpg" => Some(include_bytes!("../assets/genres/electronic.jpg")),
        "genres/classical.jpg" => Some(include_bytes!("../assets/genres/classical.jpg")),
        "genres/blues.jpg" => Some(include_bytes!("../assets/genres/blues.jpg")),
        "genres/jazz.jpg" => Some(include_bytes!("../assets/genres/jazz.jpg")),
        "genres/pop-rock.jpg" => Some(include_bytes!("../assets/genres/pop-rock.jpg")),
        "genres/hip-hop.jpg" => Some(include_bytes!("../assets/genres/hip-hop.jpg")),
        "genres/latin.jpg" => Some(include_bytes!("../assets/genres/latin.jpg")),
        "genres/international.jpg" => Some(include_bytes!("../assets/genres/international.jpg")),
        "genres/soundtrack.jpg" => Some(include_bytes!("../assets/genres/soundtrack.jpg")),
        "genres/ambient.jpg" => Some(include_bytes!("../assets/genres/ambient.jpg")),
        "genres/avant-garde.jpg" => Some(include_bytes!("../assets/genres/avant-garde.jpg")),
        "genres/folk.jpg" => Some(include_bytes!("../assets/genres/folk.jpg")),
        "genres/country.jpg" => Some(include_bytes!("../assets/genres/country.jpg")),
        "genres/rnb-soul.jpg" => Some(include_bytes!("../assets/genres/rnb-soul.jpg")),
        "genres/reggae.jpg" => Some(include_bytes!("../assets/genres/reggae.jpg")),
        "genres/new-age.jpg" => Some(include_bytes!("../assets/genres/new-age.jpg")),
        "genres/minimal.jpg" => Some(include_bytes!("../assets/genres/minimal.jpg")),
        "genres/metal.jpg" => Some(include_bytes!("../assets/genres/metal.jpg")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genre_catalog::lookup_genre_meta;

    const CANONICAL_GENRES: &[&str] = &[
        "Electronic",
        "Classical",
        "Blues",
        "Jazz",
        "Pop / Rock",
        "Hip-Hop / Rap",
        "Latin",
        "International",
        "Soundtrack",
        "Ambient",
        "Avant-Garde",
        "Folk",
        "Country",
        "R&B / Soul",
        "Reggae",
        "New Age",
        "Minimal",
        "Metal",
    ];

    #[test]
    fn every_canonical_genre_has_valid_embedded_jpeg() {
        for &name in CANONICAL_GENRES {
            assert!(lookup_genre_meta(name).is_some(), "missing metadata for {name}");
            let path = genre_asset_path(name).expect("missing asset path");
            let bytes = genre_bytes(path).expect("missing embedded bytes");
            assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "invalid JPEG header for {path}");
            assert!(bytes.len() > 4_096, "unexpectedly tiny JPEG for {path}");
        }
        assert!(genre_asset_path("Unlisted Custom Genre").is_none());
    }
}
