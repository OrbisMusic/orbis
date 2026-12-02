use crate::i18n::{t, tf};
use orbis_types::{LocaleId, format_clock};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct PlayedMeta {
    pub pct: u8,
    pub at: Instant,
}

#[derive(Debug, Clone, Default)]
pub struct QueueUiState {
    pub show_history: bool,
    pub header_menu_open: bool,
    pub radio_menu_open: bool,
    pub row_menu_slot: Option<usize>,
    pub played_meta: HashMap<String, PlayedMeta>,
    pub upcoming_limit: usize,
}

impl QueueUiState {
    pub fn has_open_menu(&self) -> bool {
        self.header_menu_open || self.radio_menu_open || self.row_menu_slot.is_some()
    }

    pub fn close_menus(&mut self) {
        self.header_menu_open = false;
        self.radio_menu_open = false;
        self.row_menu_slot = None;
    }

    pub fn upcoming_cap(&self) -> usize {
        if self.upcoming_limit == 0 { 100 } else { self.upcoming_limit }
    }
}

pub fn format_remaining_duration(seconds: f64) -> String {
    let total = if seconds.is_finite() { seconds.max(0.0).round() as u64 } else { 0 };
    if total >= 3600 { format!("{}h {:02}m", total / 3600, (total % 3600) / 60) } else { format_clock(total as f64) }
}

pub fn format_relative_ago(elapsed: Duration, locale: LocaleId) -> String {
    let secs = elapsed.as_secs();
    if secs < 45 {
        t(locale, "history.just_now").into()
    } else if secs < 90 {
        t(locale, "history.one_min_ago").into()
    } else if secs < 3600 {
        let mins = (secs / 60).to_string();
        tf(locale, "history.mins_ago", &[("n", &mins)])
    } else {
        let hrs = secs / 3600;
        if hrs == 1 {
            t(locale, "history.one_hour_ago").into()
        } else {
            let h = hrs.to_string();
            tf(locale, "history.hours_ago", &[("n", &h)])
        }
    }
}

/// How many tracks Orbit radio can pick from (up to `limit`): the library besides the seed.
pub fn count_orbit_radio_candidates(library_len: u64, seed_in_library: bool, limit: usize) -> usize {
    usize::try_from(library_len).unwrap_or(usize::MAX).saturating_sub(usize::from(seed_in_library)).min(limit)
}

#[cfg(test)]
use orbis_types::Track;
#[cfg(test)]
use orbis_types::queue_rules::{dedupe_upcoming, remove_slot, reorder_slot, retain_queued};

#[cfg(test)]
use orbis_types::queue_rules::pick_orbit_radio_tracks;

#[cfg(test)]
#[path = "logic_tests.rs"]
mod tests;
