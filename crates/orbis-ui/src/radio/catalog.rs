//! Curated directory of audiophile and independent internet radio stations.

use orbis_types::RadioStation;

#[derive(Debug, Clone, Copy)]
pub struct CuratedStation {
    pub id: &'static str,
    pub name: &'static str,
    pub stream_url: &'static str,
    pub genre: &'static str,
    pub location: &'static str,
    pub codec: &'static str,
}

impl CuratedStation {
    pub fn to_station(self) -> RadioStation {
        RadioStation {
            id: self.id.into(),
            name: self.name.into(),
            stream_url: self.stream_url.into(),
            genre: self.genre.into(),
            location: self.location.into(),
            codec: self.codec.into(),
        }
    }
}

pub const CURATED_RADIO_DIRECTORY: &[CuratedStation] = &[
    CuratedStation {
        id: "rp-main-flac",
        name: "Radio Paradise — Main Mix (FLAC)",
        stream_url: "https://stream.radioparadise.com/flac",
        genre: "Eclectic / Rock",
        location: "California, US",
        codec: "FLAC lossless",
    },
    CuratedStation {
        id: "rp-mellow-flac",
        name: "Radio Paradise — Mellow Mix (FLAC)",
        stream_url: "https://stream.radioparadise.com/mellow-flac",
        genre: "Mellow / Acoustic",
        location: "California, US",
        codec: "FLAC lossless",
    },
    CuratedStation {
        id: "rp-rock-flac",
        name: "Radio Paradise — Rock Mix (FLAC)",
        stream_url: "https://stream.radioparadise.com/rock-flac",
        genre: "Rock",
        location: "California, US",
        codec: "FLAC lossless",
    },
    CuratedStation {
        id: "rp-global-flac",
        name: "Radio Paradise — Global Mix (FLAC)",
        stream_url: "https://stream.radioparadise.com/global-flac",
        genre: "International / World",
        location: "California, US",
        codec: "FLAC lossless",
    },
    CuratedStation {
        id: "rp-serenity-flac",
        name: "Radio Paradise — Serenity (FLAC)",
        stream_url: "https://stream.radioparadise.com/serenity-flac",
        genre: "Ambient / Chill",
        location: "California, US",
        codec: "FLAC lossless",
    },
    CuratedStation {
        id: "rp-main",
        name: "Radio Paradise — Main Mix",
        stream_url: "https://stream.radioparadise.com/aac-320",
        genre: "Eclectic / Rock",
        location: "California, US",
        codec: "AAC 320k",
    },
    CuratedStation {
        id: "rp-mellow",
        name: "Radio Paradise — Mellow Mix",
        stream_url: "https://stream.radioparadise.com/mellow-320",
        genre: "Mellow / Acoustic",
        location: "California, US",
        codec: "AAC 320k",
    },
    CuratedStation {
        id: "rp-global",
        name: "Radio Paradise — Global Mix",
        stream_url: "https://stream.radioparadise.com/global-320",
        genre: "International / World",
        location: "California, US",
        codec: "AAC 320k",
    },
    CuratedStation {
        id: "somafm-groove",
        name: "SomaFM — Groove Salad",
        stream_url: "https://ice1.somafm.com/groovesalad-256-mp3",
        genre: "Ambient / Downtempo",
        location: "San Francisco, US",
        codec: "MP3 256k",
    },
    CuratedStation {
        id: "somafm-drone",
        name: "SomaFM — Drone Zone",
        stream_url: "https://ice1.somafm.com/dronezone-256-mp3",
        genre: "Space Ambient",
        location: "San Francisco, US",
        codec: "MP3 256k",
    },
    CuratedStation {
        id: "somafm-agent",
        name: "SomaFM — Secret Agent",
        stream_url: "https://ice1.somafm.com/secretagent-128-mp3",
        genre: "Lounge / Jazz",
        location: "San Francisco, US",
        codec: "MP3 128k",
    },
    CuratedStation {
        id: "somafm-lush",
        name: "SomaFM — Lush",
        stream_url: "https://ice1.somafm.com/lush-128-mp3",
        genre: "Dream Pop / Vocal",
        location: "San Francisco, US",
        codec: "MP3 128k",
    },
    CuratedStation {
        id: "fip-hifi",
        name: "FIP — Radio France",
        stream_url: "https://icecast.radiofrance.fr/fip-hifi.aac",
        genre: "Eclectic / Jazz / Soul",
        location: "Paris, FR",
        codec: "AAC 192k",
    },
    CuratedStation {
        id: "jazz24",
        name: "Jazz24",
        stream_url: "https://live.amperwave.net/direct/ppm-jazz24aac-ibc1",
        genre: "Jazz",
        location: "Seattle, US",
        codec: "AAC 128k",
    },
    CuratedStation {
        id: "swiss-jazz",
        name: "Radio Swiss Jazz",
        stream_url: "https://stream.srg-ssr.ch/m/rsj/aacp_96",
        genre: "Classic Jazz",
        location: "Basel, CH",
        codec: "AAC+ 96k",
    },
    CuratedStation {
        id: "venice-classic",
        name: "Venice Classic Radio",
        stream_url: "https://uk2.streamingpulse.com/ssl/vcr1",
        genre: "Classical",
        location: "Venice, IT",
        codec: "MP3 128k",
    },
    CuratedStation {
        id: "kexp-903",
        name: "KEXP 90.3 FM",
        stream_url: "https://kexp.streamguys1.com/kexp160.aac",
        genre: "Indie / Alternative",
        location: "Seattle, US",
        codec: "AAC 160k",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn curated_directory_entries_have_unique_ids_and_https_streams() {
        let mut ids = HashSet::new();
        for st in CURATED_RADIO_DIRECTORY {
            assert!(ids.insert(st.id), "duplicate station id {}", st.id);
            assert!(st.stream_url.starts_with("https://"), "non-https {}", st.stream_url);
        }
        assert!(CURATED_RADIO_DIRECTORY.len() >= 12);
    }
}
