use orbis_types::Track;

#[derive(Debug, Clone, Copy)]
pub struct GenreMeta {
    pub name: &'static str,
    pub summary: &'static str,
    pub detail: &'static str,
    pub traits: &'static [&'static str],
}

const GENRE_ENCYCLOPEDIA: &[GenreMeta] = &[
    GenreMeta {
        name: "Electronic",
        summary: "Electronic music centers on synthesizers, drum machines, and digital production, spanning hypnotic club grooves, melodic progressive anthems, and kinetic remix culture.",
        detail: "From Detroit techno and Chicago house to modern deep house, Afro house, and festival EDM, electronic arrangements sculpt rhythm, bass weight, and spatial texture directly in the studio.",
        traits: &["Synthesizers", "4/4 Groove", "Club & Studio", "Spatial FX"],
    },
    GenreMeta {
        name: "Classical",
        summary: "Rooted in centuries of Western art music and orchestral craftsmanship, Classical spans chamber ensembles, solo virtuosity, symphonies, and modern string crossover.",
        detail: "Defined by acoustic timbre, dynamic range, and formal architecture—from Baroque counterpoint and Romantic concertos to contemporary electric-string quartets.",
        traits: &["Strings & Orchestra", "Acoustic Dynamics", "Chamber & Symphonic"],
    },
    GenreMeta {
        name: "Blues",
        summary: "Born in the American Deep South, Blues expresses raw human feeling through twelve-bar progressions, blue notes, call-and-response phrasing, and expressive bends.",
        detail: "Its rhythmic swing and emotional directness laid the harmonic foundation for jazz, R&B, soul, and modern rock across the twentieth century.",
        traits: &["12-Bar Form", "Expressive Guitar", "Call & Response"],
    },
    GenreMeta {
        name: "Jazz",
        summary: "Jazz elevates real-time improvisation, syncopated swing, and extended harmony into an intimate musical conversation among ensemble players.",
        detail: "Stretching from New Orleans brass bands and bebop quartets to modal jazz, cool jazz, and acoustic fusion, every performance reimagines the composition live.",
        traits: &["Improvisation", "Extended Chords", "Swing & Modal"],
    },
    GenreMeta {
        name: "Pop / Rock",
        summary: "Pop and Rock pair memorable vocal hooks and immediate songwriting with driving rhythm sections, guitars, and polished studio production.",
        detail: "Evolving across decades of radio singles, indie ballads, and arena anthems, it balances emotional accessibility with vivid arrangement and melody.",
        traits: &["Vocal Hooks", "Verse-Chorus", "Melodic Drive"],
    },
    GenreMeta {
        name: "Hip-Hop / Rap",
        summary: "Built on rhythmic vocal delivery, boom-bap percussion, and crate-dug sampling, Hip-Hop turns cadence, storytelling, and low-end punch into an art form.",
        detail: "From golden-age East and West Coast storytelling to modern trap and remix production, the interplay between flow and beat defines the genre.",
        traits: &["Rhythmic Flow", "Sampling & Beats", "Low-End Punch"],
    },
    GenreMeta {
        name: "Latin",
        summary: "Latin music unites infectious Afro-Caribbean and Iberian percussion patterns—clave, reggaeton, salsa, samba, and bossa nova—with warm melodic flair.",
        detail: "Celebrated worldwide for its danceable syncopation and festive energy, contemporary Latin blends traditional rhythms with house, pop, and urban grooves.",
        traits: &["Clave Rhythm", "Percussion", "Dance Syncopation"],
    },
    GenreMeta {
        name: "International",
        summary: "International music celebrates regional folk traditions, native languages, and national heritage—from Vietnamese Quan Ho and traditional melodies to global dance styles.",
        detail: "Blending indigenous instruments, vocal ornamentation, and contemporary arrangements, it preserves cultural identity while crossing borders.",
        traits: &["Cultural Heritage", "Regional Vocals", "Traditional & Modern"],
    },
    GenreMeta {
        name: "Soundtrack",
        summary: "Soundtrack and ceremonial music is crafted to shape atmosphere, drama, and narrative momentum for stage, screen, and live events.",
        detail: "Relying on sweeping themes, fanfare brass, percussion swells, and thematic motifs, these pieces heighten emotion and frame key moments.",
        traits: &["Cinematic Themes", "Fanfare & Score", "Atmospheric"],
    },
    GenreMeta {
        name: "Ambient",
        summary: "Ambient music prioritizes tone color, slow harmonic drift, and acoustic space over traditional beat-driven song structure.",
        detail: "Pioneered as music that rewards both quiet background immersion and deep headphone listening, it weaves warm pads, field recordings, and resonant textures.",
        traits: &["Atmospheric Pads", "Slow Evolution", "Spatial Depth"],
    },
    GenreMeta {
        name: "Avant-Garde",
        summary: "Taken from the French for 'vanguard', Avant-Garde embraces experimental techniques, unconventional structures, and sonic exploration beyond the mainstream.",
        detail: "Artists in this lineage challenge expectations of melody, rhythm, and timbre, opening new creative paths that later reshape popular and art music.",
        traits: &["Experimental", "Boundary-Pushing", "Unconventional Form"],
    },
    GenreMeta {
        name: "Folk",
        summary: "Folk music carries acoustic storytelling and communal songcraft passed across generations, anchored by voice, guitar, and traditional instruments.",
        detail: "Whether rooted in rural heritage or modern singer-songwriter confessionals, its strength lies in lyrical intimacy and unvarnished acoustic warmth.",
        traits: &["Acoustic Storytelling", "Intimate Vocals", "Heritage"],
    },
    GenreMeta {
        name: "Country",
        summary: "Country blends narrative songwriting with acoustic guitars, fiddle, pedal steel, and grounded vocal harmonies rooted in rural storytelling.",
        detail: "Spanning honky-tonk classics, outlaw ballads, and contemporary crossover records, it centers on vivid lyrics and warm string timbres.",
        traits: &["Storytelling", "Acoustic & Steel", "Vocal Harmony"],
    },
    GenreMeta {
        name: "R&B / Soul",
        summary: "R&B and Soul unite gospel-rooted vocal expression with pocket grooves, warm Rhodes keys, and lush basslines.",
        detail: "From classic Motown and Stax horn sections to neo-soul and modern alternative R&B, vocal nuance and groove intimacy remain at its heart.",
        traits: &["Soulful Vocals", "Pocket Groove", "Warm Keys"],
    },
    GenreMeta {
        name: "Reggae",
        summary: "Originating in Jamaica, Reggae pairs relaxed off-beat guitar skanks with deep dub basslines and socially conscious lyricism.",
        detail: "Its unhurried tempo and spacious studio echo shaped dub production and influenced electronic and pop music worldwide.",
        traits: &["Off-Beat Skank", "Deep Bass", "Dub Space"],
    },
    GenreMeta {
        name: "New Age",
        summary: "New Age combines gentle acoustic instruments, warm synthesizer washes, and serene pacing designed for calm reflection and focus.",
        detail: "Drawing lightly from classical harp, world flutes, and ambient textures, it fosters clarity and restful listening.",
        traits: &["Serene Pacing", "Gentle Acoustics", "Contemplative"],
    },
    GenreMeta {
        name: "Minimal",
        summary: "Minimal music strips arrangements back to essential repeating motifs, subtle phase shifts, and crisp negative space.",
        detail: "Every delicate change in pulse, timbre, or filter resonance carries magnified weight across an uncluttered canvas.",
        traits: &["Repeating Motifs", "Negative Space", "Precision Pulse"],
    },
    GenreMeta {
        name: "Metal",
        summary: "Metal channels high-gain guitar riffs, thunderous drumming, and virtuosic intensity into dramatic, high-impact sonic architecture.",
        detail: "Ranging from classic heavy metal and progressive epics to melodic and atmospheric subgenres, precision and power drive every passage.",
        traits: &["High-Gain Riffs", "Dynamic Power", "Virtuosic"],
    },
];

pub fn lookup_genre_meta(name: &str) -> Option<&'static GenreMeta> {
    GENRE_ENCYCLOPEDIA.iter().find(|g| g.name.eq_ignore_ascii_case(name))
}

fn is_placeholder_genre(raw: &str) -> bool {
    let low = raw.trim().to_lowercase();
    low.is_empty() || matches!(low.as_str(), "lossless" | "audio" | "unknown" | "other" | "misc" | "genre" | "none")
}

fn canonicalize_tag(raw: &str) -> String {
    let low = raw.trim().to_lowercase();
    match low.as_str() {
        "electronica" | "edm" | "house" | "deep house" | "afro house" | "techno" | "dance" | "trance" | "dubstep" | "downtempo" | "electronic" => "Electronic".into(),
        "space ambient" | "ambient" | "chillout" | "drone" => "Ambient".into(),
        "hip-hop" | "hip hop" | "rap" | "trap" | "hip-hop / rap" => "Hip-Hop / Rap".into(),
        "pop" | "rock" | "indie" | "alternative" | "pop/rock" | "pop / rock" | "ballad" => "Pop / Rock".into(),
        "r&b" | "rnb" | "soul" | "funk" | "r&b / soul" => "R&B / Soul".into(),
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
    } else if has(&["house", "techno", "remix", "rmx", "dj.", "dj_", "nonstop", "dance", "edm", "elektronomia", "tonyz", "alan walker", "ncs", "ncn", "club", "bass", "groove", "digidi"]) {
        "Electronic"
    } else if has(&["sự kiện", "su kien", "hội trường", "vinh danh", "bế mạc", "đại biểu", "event", "hùng tráng", "celebration", "opening", "soundtrack", "ost", "power team", "quốc ca", "quoc ca"]) {
        "Soundtrack"
    } else if has(&["quan họ", "quan ho", "hương sen", "mái tóc", "đồi cỏ non", "hòa bình", "hoa binh", "linedance", "금요동호회", "viet nam", "việt nam", "vn"]) {
        "International"
    } else if has(&["ambient", "meditation", "sleep", "chill"]) {
        "Ambient"
    } else {
        "Pop / Rock"
    }
}

/// Resolves a track to a genuine music genre, ignoring format placeholders like "Lossless".
pub fn resolve_track_genre(track: &Track) -> String {
    if !is_placeholder_genre(&track.genre) {
        return canonicalize_tag(&track.genre);
    }
    infer_from_metadata(track).to_string()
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
        assert_eq!(resolve_track_genre(&mk("Bond - Victory", "Bond Quartet", "Lossless")), "Classical");
        assert_eq!(resolve_track_genre(&mk("2PAC - All Eyes On Me", "Unknown", "Audio")), "Hip-Hop / Rap");
        assert_eq!(resolve_track_genre(&mk("Lambada Remix", "Kaoma", "")), "Latin");
        assert_eq!(resolve_track_genre(&mk("Stormy Monday", "Artist", "Blues")), "Blues");
        assert!(lookup_genre_meta("Electronic").is_some());
        assert!(lookup_genre_meta("Avant-Garde").is_some());
    }
}
