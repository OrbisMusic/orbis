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
        "indie / alternative" | "indie" | "alternative" => Some("genres/indie-alternative.jpg"),
        "dance / house" | "dance" | "house" => Some("genres/dance-house.jpg"),
        "funk / disco" | "funk" | "disco" => Some("genres/funk-disco.jpg"),
        "vocal" => Some("genres/vocal.jpg"),
        "lo-fi / chill" | "lo-fi" | "lofi" | "chill" => Some("genres/lofi-chill.jpg"),
        "punk" => Some("genres/punk.jpg"),
        "holiday" => Some("genres/holiday.jpg"),
        "comedy / spoken" | "comedy" | "spoken" => Some("genres/comedy-spoken.jpg"),
        "children's" | "children" => Some("genres/childrens.jpg"),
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
        "genres/indie-alternative.jpg" => Some(include_bytes!("../assets/genres/indie-alternative.jpg")),
        "genres/dance-house.jpg" => Some(include_bytes!("../assets/genres/dance-house.jpg")),
        "genres/funk-disco.jpg" => Some(include_bytes!("../assets/genres/funk-disco.jpg")),
        "genres/vocal.jpg" => Some(include_bytes!("../assets/genres/vocal.jpg")),
        "genres/lofi-chill.jpg" => Some(include_bytes!("../assets/genres/lofi-chill.jpg")),
        "genres/punk.jpg" => Some(include_bytes!("../assets/genres/punk.jpg")),
        "genres/holiday.jpg" => Some(include_bytes!("../assets/genres/holiday.jpg")),
        "genres/comedy-spoken.jpg" => Some(include_bytes!("../assets/genres/comedy-spoken.jpg")),
        "genres/childrens.jpg" => Some(include_bytes!("../assets/genres/childrens.jpg")),
        _ => None,
    }
}

/// Bundled "Made for you" mix backdrops; `Mix::art` picks one (a file of the same name in the app
/// support `mixes/` folder overrides it).
pub const MIX_ART: [&str; 10] = [
    "mixes/mix-0.jpg",
    "mixes/mix-1.jpg",
    "mixes/mix-2.jpg",
    "mixes/mix-3.jpg",
    "mixes/mix-4.jpg",
    "mixes/mix-5.jpg",
    "mixes/mix-6.jpg",
    "mixes/mix-7.jpg",
    "mixes/mix-8.jpg",
    "mixes/mix-9.jpg",
];

/// The same art on white, for the Home hero of a light page; `Mix::art` picks here too.
pub const MIX_ART_LIGHT: [&str; 10] = [
    "mixes/light/mix-0.jpg",
    "mixes/light/mix-1.jpg",
    "mixes/light/mix-2.jpg",
    "mixes/light/mix-3.jpg",
    "mixes/light/mix-4.jpg",
    "mixes/light/mix-5.jpg",
    "mixes/light/mix-6.jpg",
    "mixes/light/mix-7.jpg",
    "mixes/light/mix-8.jpg",
    "mixes/light/mix-9.jpg",
];

pub fn mix_art_bytes(path: &str) -> Option<&'static [u8]> {
    match path {
        "mixes/mix-0.jpg" => Some(include_bytes!("../assets/mixes/mix-0.jpg")),
        "mixes/mix-1.jpg" => Some(include_bytes!("../assets/mixes/mix-1.jpg")),
        "mixes/mix-2.jpg" => Some(include_bytes!("../assets/mixes/mix-2.jpg")),
        "mixes/mix-3.jpg" => Some(include_bytes!("../assets/mixes/mix-3.jpg")),
        "mixes/mix-4.jpg" => Some(include_bytes!("../assets/mixes/mix-4.jpg")),
        "mixes/mix-5.jpg" => Some(include_bytes!("../assets/mixes/mix-5.jpg")),
        "mixes/mix-6.jpg" => Some(include_bytes!("../assets/mixes/mix-6.jpg")),
        "mixes/mix-7.jpg" => Some(include_bytes!("../assets/mixes/mix-7.jpg")),
        "mixes/mix-8.jpg" => Some(include_bytes!("../assets/mixes/mix-8.jpg")),
        "mixes/mix-9.jpg" => Some(include_bytes!("../assets/mixes/mix-9.jpg")),
        "mixes/light/mix-0.jpg" => Some(include_bytes!("../assets/mixes/light/mix-0.jpg")),
        "mixes/light/mix-1.jpg" => Some(include_bytes!("../assets/mixes/light/mix-1.jpg")),
        "mixes/light/mix-2.jpg" => Some(include_bytes!("../assets/mixes/light/mix-2.jpg")),
        "mixes/light/mix-3.jpg" => Some(include_bytes!("../assets/mixes/light/mix-3.jpg")),
        "mixes/light/mix-4.jpg" => Some(include_bytes!("../assets/mixes/light/mix-4.jpg")),
        "mixes/light/mix-5.jpg" => Some(include_bytes!("../assets/mixes/light/mix-5.jpg")),
        "mixes/light/mix-6.jpg" => Some(include_bytes!("../assets/mixes/light/mix-6.jpg")),
        "mixes/light/mix-7.jpg" => Some(include_bytes!("../assets/mixes/light/mix-7.jpg")),
        "mixes/light/mix-8.jpg" => Some(include_bytes!("../assets/mixes/light/mix-8.jpg")),
        "mixes/light/mix-9.jpg" => Some(include_bytes!("../assets/mixes/light/mix-9.jpg")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genre_catalog::GENRE_ENCYCLOPEDIA;

    #[test]
    fn every_canonical_genre_has_valid_embedded_jpeg() {
        assert_eq!(GENRE_ENCYCLOPEDIA.len(), 27);
        for meta in GENRE_ENCYCLOPEDIA {
            let path = genre_asset_path(meta.name).expect("missing asset path");
            let bytes = genre_bytes(path).expect("missing embedded bytes");
            assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "invalid JPEG header for {path}");
            assert!(bytes.len() > 4_096, "unexpectedly tiny JPEG for {path}");
        }
        assert!(genre_asset_path("Unlisted Custom Genre").is_none());
    }

    #[test]
    fn every_mix_art_is_an_embedded_jpeg() {
        for path in MIX_ART.into_iter().chain(MIX_ART_LIGHT) {
            let bytes = mix_art_bytes(path).expect("missing embedded mix art");
            assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && bytes.len() > 4_096, "bad JPEG {path}");
        }
    }

    #[test]
    fn every_genre_text_key_resolves_in_english() {
        for meta in GENRE_ENCYCLOPEDIA {
            for &k in [meta.summary, meta.detail].iter().chain(meta.traits) {
                assert_ne!(crate::i18n::t(orbis_types::LocaleId::En, k), k, "missing locale key {k}");
            }
        }
    }
}
