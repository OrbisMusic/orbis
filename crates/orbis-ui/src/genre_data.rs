//! Canonical music genre encyclopedia (27 major popular genres).

#[derive(Debug, Clone, Copy)]
/// `summary`, `detail` and `traits` hold locale keys (`genre.<slug>.*`), resolved with `i18n::t`.
pub struct GenreMeta {
    pub name: &'static str,
    pub summary: &'static str,
    pub detail: &'static str,
    pub traits: &'static [&'static str],
}

pub const GENRE_ENCYCLOPEDIA: &[GenreMeta] = &[
    GenreMeta {
        name: "Electronic",
        summary: "genre.electronic.summary",
        detail: "genre.electronic.detail",
        traits: &["genre.electronic.trait1", "genre.electronic.trait2", "genre.electronic.trait3", "genre.electronic.trait4"],
    },
    GenreMeta {
        name: "Classical",
        summary: "genre.classical.summary",
        detail: "genre.classical.detail",
        traits: &["genre.classical.trait1", "genre.classical.trait2", "genre.classical.trait3"],
    },
    GenreMeta {
        name: "Blues",
        summary: "genre.blues.summary",
        detail: "genre.blues.detail",
        traits: &["genre.blues.trait1", "genre.blues.trait2", "genre.blues.trait3"],
    },
    GenreMeta {
        name: "Jazz",
        summary: "genre.jazz.summary",
        detail: "genre.jazz.detail",
        traits: &["genre.jazz.trait1", "genre.jazz.trait2", "genre.jazz.trait3"],
    },
    GenreMeta {
        name: "Pop / Rock",
        summary: "genre.pop_rock.summary",
        detail: "genre.pop_rock.detail",
        traits: &["genre.pop_rock.trait1", "genre.pop_rock.trait2", "genre.pop_rock.trait3"],
    },
    GenreMeta {
        name: "Hip-Hop / Rap",
        summary: "genre.hip_hop_rap.summary",
        detail: "genre.hip_hop_rap.detail",
        traits: &["genre.hip_hop_rap.trait1", "genre.hip_hop_rap.trait2", "genre.hip_hop_rap.trait3"],
    },
    GenreMeta {
        name: "Latin",
        summary: "genre.latin.summary",
        detail: "genre.latin.detail",
        traits: &["genre.latin.trait1", "genre.latin.trait2", "genre.latin.trait3"],
    },
    GenreMeta {
        name: "International",
        summary: "genre.international.summary",
        detail: "genre.international.detail",
        traits: &["genre.international.trait1", "genre.international.trait2", "genre.international.trait3"],
    },
    GenreMeta {
        name: "Soundtrack",
        summary: "genre.soundtrack.summary",
        detail: "genre.soundtrack.detail",
        traits: &["genre.soundtrack.trait1", "genre.soundtrack.trait2", "genre.soundtrack.trait3"],
    },
    GenreMeta {
        name: "Ambient",
        summary: "genre.ambient.summary",
        detail: "genre.ambient.detail",
        traits: &["genre.ambient.trait1", "genre.ambient.trait2", "genre.ambient.trait3"],
    },
    GenreMeta {
        name: "Avant-Garde",
        summary: "genre.avant_garde.summary",
        detail: "genre.avant_garde.detail",
        traits: &["genre.avant_garde.trait1", "genre.avant_garde.trait2", "genre.avant_garde.trait3"],
    },
    GenreMeta {
        name: "Folk",
        summary: "genre.folk.summary",
        detail: "genre.folk.detail",
        traits: &["genre.folk.trait1", "genre.folk.trait2", "genre.folk.trait3"],
    },
    GenreMeta {
        name: "Country",
        summary: "genre.country.summary",
        detail: "genre.country.detail",
        traits: &["genre.country.trait1", "genre.country.trait2", "genre.country.trait3"],
    },
    GenreMeta {
        name: "R&B / Soul",
        summary: "genre.r_b_soul.summary",
        detail: "genre.r_b_soul.detail",
        traits: &["genre.r_b_soul.trait1", "genre.r_b_soul.trait2", "genre.r_b_soul.trait3"],
    },
    GenreMeta {
        name: "Reggae",
        summary: "genre.reggae.summary",
        detail: "genre.reggae.detail",
        traits: &["genre.reggae.trait1", "genre.reggae.trait2", "genre.reggae.trait3"],
    },
    GenreMeta {
        name: "New Age",
        summary: "genre.new_age.summary",
        detail: "genre.new_age.detail",
        traits: &["genre.new_age.trait1", "genre.new_age.trait2", "genre.new_age.trait3"],
    },
    GenreMeta {
        name: "Minimal",
        summary: "genre.minimal.summary",
        detail: "genre.minimal.detail",
        traits: &["genre.minimal.trait1", "genre.minimal.trait2", "genre.minimal.trait3"],
    },
    GenreMeta {
        name: "Metal",
        summary: "genre.metal.summary",
        detail: "genre.metal.detail",
        traits: &["genre.metal.trait1", "genre.metal.trait2", "genre.metal.trait3"],
    },
    GenreMeta {
        name: "Indie / Alternative",
        summary: "genre.indie_alternative.summary",
        detail: "genre.indie_alternative.detail",
        traits: &["genre.indie_alternative.trait1", "genre.indie_alternative.trait2", "genre.indie_alternative.trait3"],
    },
    GenreMeta {
        name: "Dance / House",
        summary: "genre.dance_house.summary",
        detail: "genre.dance_house.detail",
        traits: &["genre.dance_house.trait1", "genre.dance_house.trait2", "genre.dance_house.trait3"],
    },
    GenreMeta {
        name: "Funk / Disco",
        summary: "genre.funk_disco.summary",
        detail: "genre.funk_disco.detail",
        traits: &["genre.funk_disco.trait1", "genre.funk_disco.trait2", "genre.funk_disco.trait3"],
    },
    GenreMeta {
        name: "Vocal",
        summary: "genre.vocal.summary",
        detail: "genre.vocal.detail",
        traits: &["genre.vocal.trait1", "genre.vocal.trait2", "genre.vocal.trait3"],
    },
    GenreMeta {
        name: "Lo-Fi / Chill",
        summary: "genre.lo_fi_chill.summary",
        detail: "genre.lo_fi_chill.detail",
        traits: &["genre.lo_fi_chill.trait1", "genre.lo_fi_chill.trait2", "genre.lo_fi_chill.trait3"],
    },
    GenreMeta {
        name: "Punk",
        summary: "genre.punk.summary",
        detail: "genre.punk.detail",
        traits: &["genre.punk.trait1", "genre.punk.trait2", "genre.punk.trait3"],
    },
    GenreMeta {
        name: "Holiday",
        summary: "genre.holiday.summary",
        detail: "genre.holiday.detail",
        traits: &["genre.holiday.trait1", "genre.holiday.trait2", "genre.holiday.trait3"],
    },
    GenreMeta {
        name: "Comedy / Spoken",
        summary: "genre.comedy_spoken.summary",
        detail: "genre.comedy_spoken.detail",
        traits: &["genre.comedy_spoken.trait1", "genre.comedy_spoken.trait2", "genre.comedy_spoken.trait3"],
    },
    GenreMeta {
        name: "Children's",
        summary: "genre.children_s.summary",
        detail: "genre.children_s.detail",
        traits: &["genre.children_s.trait1", "genre.children_s.trait2", "genre.children_s.trait3"],
    },
];
