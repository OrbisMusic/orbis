//! Canonical music genre encyclopedia (27 major popular genres).

#[derive(Debug, Clone, Copy)]
pub struct GenreMeta {
    pub name: &'static str,
    pub summary: &'static str,
    pub detail: &'static str,
    pub traits: &'static [&'static str],
}

pub const GENRE_ENCYCLOPEDIA: &[GenreMeta] = &[
    GenreMeta {
        name: "Electronic",
        summary: "Electronic music centers on synthesizers, drum machines, and digital production, spanning hypnotic club grooves, melodic anthems, and sound-design architecture.",
        detail: "From Detroit techno and analog modular experiments to synthwave and festival anthems, electronic arrangements sculpt rhythm, bass weight, and spatial texture directly in the studio.",
        traits: &[
            "Synthesizers",
            "Sound Design",
            "Modular & Studio",
            "Spatial FX",
        ],
    },
    GenreMeta {
        name: "Classical",
        summary: "Rooted in centuries of Western art music and orchestral craftsmanship, Classical spans chamber ensembles, solo virtuosity, symphonies, and modern string crossover.",
        detail: "Defined by acoustic timbre, dynamic range, and formal architecture—from Baroque counterpoint and Romantic concertos to contemporary string quartets.",
        traits: &[
            "Strings & Orchestra",
            "Acoustic Dynamics",
            "Chamber & Symphonic",
        ],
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
        detail: "Evolving across decades of radio singles, power ballads, and arena anthems, it balances emotional accessibility with vivid arrangement and melody.",
        traits: &["Vocal Hooks", "Verse-Chorus", "Melodic Drive"],
    },
    GenreMeta {
        name: "Hip-Hop / Rap",
        summary: "Built on rhythmic vocal delivery, boom-bap percussion, and crate-dug sampling, Hip-Hop turns cadence, storytelling, and low-end punch into an art form.",
        detail: "From golden-age East and West Coast storytelling to modern trap and beat-tape production, the interplay between flow and beat defines the genre.",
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
        summary: "International music celebrates regional folk traditions, native languages, and national heritage—from Vietnamese Quan Ho and Asian classics to global melodies.",
        detail: "Blending indigenous instruments, vocal ornamentation, and contemporary arrangements, it preserves cultural identity while crossing borders.",
        traits: &[
            "Cultural Heritage",
            "Regional Vocals",
            "Traditional & Modern",
        ],
    },
    GenreMeta {
        name: "Soundtrack",
        summary: "Soundtrack and ceremonial music is crafted to shape atmosphere, drama, and narrative momentum for film, television, stage, and live events.",
        detail: "Relying on sweeping themes, fanfare brass, orchestral swells, and thematic motifs, these pieces heighten emotion and frame key moments.",
        traits: &["Cinematic Themes", "Orchestral Score", "Atmospheric"],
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
    GenreMeta {
        name: "Indie / Alternative",
        summary: "Indie and Alternative champion independent spirit, textured guitars, and idiosyncratic songwriting outside mainstream commercial templates.",
        detail: "Spanning dream pop, shoegaze, alt-rock, and bedroom indie, it prizes authentic tone, atmospheric production, and personal voice.",
        traits: &["Independent Spirit", "Textured Guitars", "Alt Songcraft"],
    },
    GenreMeta {
        name: "Dance / House",
        summary: "Dance and House revolve around an infectious four-on-the-floor pulse, warm basslines, and hypnotic club-floor momentum.",
        detail: "From Chicago deep house and Afro house to progressive club mixes and uplifting dance anthems, groove continuity keeps listeners moving.",
        traits: &["4/4 Pulse", "Club Groove", "Deep & Afro House"],
    },
    GenreMeta {
        name: "Funk / Disco",
        summary: "Funk and Disco lock syncopated slap bass, crisp chicken-scratch guitar, and shimmering horn or string lines into pure rhythmic joy.",
        detail: "Pioneered in the 1970s and endlessly sampled since, its pocket drumming and dancefloor exuberance power generations of pop and house.",
        traits: &["Syncopated Bass", "Tight Pocket", "Horns & Strings"],
    },
    GenreMeta {
        name: "Vocal",
        summary: "Vocal music places the human voice front and center—celebrating phrasing, breath, intimacy, and timeless standard interpretation.",
        detail: "From Great American Songbook crooners and jazz torch singers to chamber choirs and modern acoustic vocalists, lyric delivery leads every bar.",
        traits: &[
            "Expressive Phrasing",
            "Intimate Delivery",
            "Timeless Standards",
        ],
    },
    GenreMeta {
        name: "Lo-Fi / Chill",
        summary: "Lo-Fi and Chill pair dusty analog warmth, tape crackle, and jazzy chord loops with unhurried downtempo beats ideal for focus.",
        detail: "Blending hip-hop swing, mellow Rhodes chords, and soft ambient texture, it transforms late-night study and quiet hours into a cozy soundscape.",
        traits: &["Warm Tape Tone", "Downtempo Beats", "Focus & Study"],
    },
    GenreMeta {
        name: "Punk",
        summary: "Punk strips rock down to raw adrenaline, fast power chords, defiant lyrics, and DIY immediacy forged in underground clubs.",
        detail: "From 1970s garage roots and post-punk art bands to melodic hardcore, its stripped-back energy remains one of rock's purest catalysts.",
        traits: &["Raw Energy", "Fast Power Chords", "DIY Spirit"],
    },
    GenreMeta {
        name: "Holiday",
        summary: "Holiday music gathers beloved seasonal classics, cozy winter jazz standards, and festive choral arrangements across decades.",
        detail: "Blending nostalgic orchestral warmth, acoustic carols, and fireside piano trios, it sets an unmistakable seasonal atmosphere.",
        traits: &["Seasonal Classics", "Warm Arrangements", "Festive Mood"],
    },
    GenreMeta {
        name: "Comedy / Spoken",
        summary: "Comedy and Spoken Word spotlight wit, storytelling, stand-up timing, poetry readings, and vivid vocal performance.",
        detail: "Stripped of instrumentation or framed by minimalist accompaniment, cadence, punchline rhythm, and presence carry the entire stage.",
        traits: &["Stand-Up & Wit", "Spoken Poetry", "Live Storytelling"],
    },
    GenreMeta {
        name: "Children's",
        summary: "Children's music sparks imagination and play through bright melodies, storybook themes, gentle lullabies, and sing-along choruses.",
        detail: "Spanning classic animated scores, acoustic sing-alongs, and soothing bedtime instrumentals designed for listeners of every age.",
        traits: &["Storybook Melodies", "Sing-Along", "Gentle Lullabies"],
    },
];
