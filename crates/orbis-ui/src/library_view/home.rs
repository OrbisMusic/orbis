//! The Home modules' library facts (`HomeFacts`): read once per catalog or history change while Home shows them.

use super::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::QueryRequest;
use orbis_types::home_view::HomeFacts;

/// The last facts read, kept through a change so nothing flashes.
#[derive(Default)]
pub struct HomeRead {
    value: Option<HomeFacts>,
    /// Bumped by every catalog change.
    epoch: u64,
    /// `(epoch, history key)` of the last read sent; a failed read is not retried before the next change.
    asked: Option<(u64, u64)>,
}

impl HomeRead {
    pub(super) fn invalidate(&mut self) {
        self.epoch += 1;
    }

    fn stale(&self, history: u64) -> bool {
        self.asked != Some((self.epoch, history))
    }

    /// Takes the read sent at `at`; true when what is shown changed. Only the latest read counts.
    fn landed(&mut self, at: (u64, u64), got: Option<HomeFacts>) -> bool {
        match got {
            Some(f) if self.asked == Some(at) && self.value.as_ref() != Some(&f) => {
                self.value = Some(f);
                true
            }
            _ => false,
        }
    }
}

impl LibraryPages {
    /// The last facts read; `None` before the first answer.
    pub fn home_facts(&self) -> Option<&HomeFacts> {
        self.home.value.as_ref()
    }

    /// Whether the facts must be read for this catalog state and history (`history_key` changes with it).
    pub fn home_facts_stale(&self, history_key: u64) -> bool {
        self.home.stale(history_key)
    }

    /// Reads the facts unless this catalog state and history were read already: `played` holds one track id per play,
    /// and `top` artists are ranked. Call (via `after_render`) while Home shows them.
    pub fn want_home_facts(&mut self, history_key: u64, played: Vec<String>, top: usize, cx: &mut Context<'_, OrbisApp>) {
        if !self.home.stale(history_key) {
            return;
        }
        let at = (self.home.epoch, history_key);
        self.home.asked = Some(at);
        let queries = self.cache.queries.clone();
        cx.spawn(async move |this, cx| {
            let got = queries.ask(|r| QueryRequest::HomeFacts(played, top, r)).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.home.landed(at, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::HomeRead;
    use orbis_types::home_view::HomeFacts;

    fn of(tracks: u64) -> Option<HomeFacts> {
        Some(HomeFacts { tracks, ..Default::default() })
    }

    #[test]
    fn home_facts_read_once_per_change_and_keep_only_the_latest_answer() {
        let mut h = HomeRead::default();
        assert!(h.stale(1));
        h.asked = Some((h.epoch, 1));
        assert!(!h.stale(1), "one read per catalog state and history");
        assert!(h.stale(2), "the history moved");
        let first = (h.epoch, 1);
        h.asked = Some((h.epoch, 2));
        assert!(!h.landed(first, of(3)), "an older read is dropped");
        assert!(h.landed((h.epoch, 2), of(4)));
        assert!(!h.landed((h.epoch, 2), of(4)), "the same answer repaints nothing");
        h.invalidate();
        assert!(h.stale(2), "a catalog change reads again");
        assert_eq!(h.value.as_ref().map(|v| v.tracks), Some(4), "kept until the new answer");
    }
}
