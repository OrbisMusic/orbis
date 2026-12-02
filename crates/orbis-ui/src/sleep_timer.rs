//! Controls ▸ Sleep Timer: pauses playback after N minutes or when the current track ends.

use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use gpui::{Context, Menu, MenuItem};
use orbis_types::LocaleId;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// `minutes`: 0 turns the timer off, [`END_OF_TRACK`] waits for the current track to finish.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = orbis, no_json)]
pub struct SetSleepTimer {
    pub minutes: u32,
}

pub const END_OF_TRACK: u32 = u32::MAX;
const PRESETS: [u32; 5] = [15, 30, 45, 60, 90];

#[derive(Debug, Clone, PartialEq)]
pub enum SleepTimer {
    At(Instant),
    EndOfTrack(String),
}

/// The armed choice, for the menu tick: menus are rebuilt without access to the app.
static ACTIVE: AtomicU32 = AtomicU32::new(0);

fn label(loc: LocaleId, minutes: u32) -> String {
    match minutes {
        0 => t(loc, "sleep.off").to_string(),
        END_OF_TRACK => t(loc, "sleep.end_of_track").to_string(),
        n => tf(loc, "sleep.minutes", &[("n", &n.to_string())]),
    }
}

pub fn submenu(loc: LocaleId) -> MenuItem {
    let active = ACTIVE.load(Ordering::Relaxed);
    // gpui menus have no checked state, so the tick is part of the label (as in the Layout submenu).
    let item = |m: u32| {
        let mark = if m == active { "✓ " } else { "    " };
        MenuItem::action(format!("{mark}{}", label(loc, m)), SetSleepTimer { minutes: m })
    };
    let mut items = vec![item(0), MenuItem::separator()];
    items.extend(PRESETS.map(item));
    items.extend([MenuItem::separator(), item(END_OF_TRACK)]);
    MenuItem::submenu(Menu { name: t(loc, "menu.bar.sleep_timer").into(), items })
}

impl OrbisApp {
    pub fn set_sleep_timer(&mut self, minutes: u32, cx: &mut Context<'_, Self>) {
        self.sleep_timer = match minutes {
            0 => None,
            END_OF_TRACK => self.current_track().map(|t| SleepTimer::EndOfTrack(t.id.clone())),
            n => Some(SleepTimer::At(Instant::now() + Duration::from_secs(u64::from(n) * 60))),
        };
        let loc = self.session.locale;
        let shown = if self.sleep_timer.is_some() { minutes } else { 0 };
        self.notify_toast(if shown == 0 { t(loc, "toast.sleep_off").to_string() } else { tf(loc, "toast.sleep_set", &[("when", &label(loc, shown))]) });
        self.sync_sleep_menu(shown, cx);
    }

    fn sync_sleep_menu(&self, active: u32, cx: &mut Context<'_, Self>) {
        ACTIVE.store(active, Ordering::Relaxed);
        crate::app_menus::set_localized_menus(cx, self.session.locale);
    }

    /// Resuming after the deadline passed while paused must not pause again straight away.
    pub(crate) fn drop_expired_sleep_timer(&mut self) {
        if matches!(self.sleep_timer, Some(SleepTimer::At(d)) if Instant::now() >= d) {
            self.sleep_timer = None;
        }
    }

    /// A manual skip moves "end of track" to the new track instead of pausing it.
    pub(crate) fn follow_sleep_timer_track(&mut self) {
        let cur = self.current_track().map(|t| t.id.clone());
        if let (Some(SleepTimer::EndOfTrack(id)), Some(cur)) = (&mut self.sleep_timer, cur) {
            *id = cur;
        }
    }

    /// Called every tick; returns true when it paused playback.
    pub(crate) fn poll_sleep_timer(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let Some(timer) = &self.sleep_timer else {
            // drop_expired_sleep_timer has no cx to rebuild the menu; untick it here.
            if ACTIVE.load(Ordering::Relaxed) != 0 {
                self.sync_sleep_menu(0, cx);
            }
            return false;
        };
        let cur = self.current_track().map(|t| (t.id.as_str(), self.session.elapsed, t.duration));
        let (due, moved_on) = sleep_due(timer, Instant::now(), cur);
        // Radio is not part of is_playing(); toggle_play stops it.
        if !due || !(self.is_playing() || self.radio_player.is_playing()) {
            return false;
        }
        self.sleep_timer = None;
        self.toggle_play();
        if moved_on {
            self.seek_to(0.0);
        }
        self.notify_toast(t(self.session.locale, "toast.sleep_paused"));
        self.sync_sleep_menu(0, cx);
        true
    }
}

/// `(due, moved_on)`; `cur` is the current track's (id, elapsed, duration).
fn sleep_due(timer: &SleepTimer, now: Instant, cur: Option<(&str, f64, f64)>) -> (bool, bool) {
    match timer {
        SleepTimer::At(deadline) => (now >= *deadline, false),
        // Pause just before the end so the next track never starts; a gapless hand-off can still beat a 200 ms tick.
        SleepTimer::EndOfTrack(id) => match cur {
            Some((cur_id, elapsed, dur)) if cur_id == id => (elapsed >= dur - 0.3, false),
            _ => (true, true),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_due_cases() {
        let now = Instant::now();
        let at = |d| SleepTimer::At(d);
        assert_eq!(sleep_due(&at(now + Duration::from_secs(5)), now, None), (false, false));
        assert_eq!(sleep_due(&at(now), now, None), (true, false));
        let eot = SleepTimer::EndOfTrack("a".into());
        assert_eq!(sleep_due(&eot, now, Some(("a", 100.0, 200.0))), (false, false));
        assert_eq!(sleep_due(&eot, now, Some(("a", 199.8, 200.0))), (true, false));
        assert_eq!(sleep_due(&eot, now, Some(("b", 0.1, 200.0))), (true, true));
        assert_eq!(sleep_due(&eot, now, None), (true, true));
    }
}
