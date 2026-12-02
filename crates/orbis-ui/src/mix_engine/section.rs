//! Parts of the day and the "Made for you" hub's sections.

use super::DAY;

/// Which of the six parts of the day (from 0, 5, 9, 12, 17 and 21 h) a local time falls in.
pub fn day_slot(local_secs: u64) -> u8 {
    let hour = local_secs % DAY / 3600;
    [0, 5, 9, 12, 17, 21].iter().rposition(|&h| hour >= h).unwrap_or(0) as u8
}

pub(super) const DAY_KEYS: [&str; 7] = ["day.0", "day.1", "day.2", "day.3", "day.4", "day.5", "day.6"];
pub(super) const SLOT_KEYS: [&str; 6] = ["slot.0", "slot.1", "slot.2", "slot.3", "slot.4", "slot.5"];

/// Which section of the "Made for you" hub a mix key belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixSection {
    Daylist,
    Daily,
    Top,
    Discover,
    TimeCapsule,
    Moods,
    Other,
}

pub fn mix_section(key: &str) -> MixSection {
    match key {
        "daylist" => MixSection::Daylist,
        "repeat" | "rediscover" | "favorites" => MixSection::Top,
        "discover" | "fresh" => MixSection::Discover,
        "slow" | "energy" => MixSection::Moods,
        k if k.starts_with("genre:") => MixSection::Daily,
        k if k.starts_with("decade:") => MixSection::TimeCapsule,
        _ => MixSection::Other,
    }
}
