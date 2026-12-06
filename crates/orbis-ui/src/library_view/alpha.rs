//! Cached `#`, `A–Z` bucket row offsets for the active Albums / Artists / Tracks listing.

use super::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::{Context, Task};
use orbis_types::QueryRequest;
use orbis_types::alpha::{AlphaIndex, AlphaTarget};

#[derive(Default)]
pub struct AlphaCache {
    epoch: u64,
    value: Option<(AlphaTarget, AlphaIndex)>,
    asked: Option<(u64, AlphaTarget)>,
    task: Option<Task<()>>,
}

impl AlphaCache {
    pub fn invalidate(&mut self) -> bool {
        self.epoch += 1;
        self.task = None;
        self.value.is_some()
    }

    pub fn get(&self, target: &AlphaTarget) -> Option<&AlphaIndex> {
        self.value.as_ref().filter(|(t, _)| t == target).map(|(_, idx)| idx)
    }

    pub fn begin(&mut self, target: &AlphaTarget) -> Option<u64> {
        if !target.is_alpha() {
            return None;
        }
        if self.asked.as_ref().is_some_and(|(e, t)| *e == self.epoch && t == target) {
            return None;
        }
        self.asked = Some((self.epoch, target.clone()));
        Some(self.epoch)
    }

    pub fn landed(&mut self, epoch: u64, target: AlphaTarget, got: Option<AlphaIndex>) -> bool {
        let Some(idx) = got.filter(|_| epoch == self.epoch) else { return false };
        let same = self.value.as_ref().is_some_and(|(t, old)| *t == target && *old == idx);
        self.value = Some((target, idx));
        !same
    }
}

impl LibraryPages {
    pub fn alpha_index(&self, target: &AlphaTarget) -> Option<&AlphaIndex> {
        self.alpha.get(target)
    }

    pub fn want_alpha_index(&mut self, target: AlphaTarget, cx: &mut Context<'_, OrbisApp>) {
        let Some(epoch) = self.alpha.begin(&target) else { return };
        let queries = self.cache.queries.clone();
        // Dropping the previous Task closes its Reply channel so `readers` skips superseded scans.
        self.alpha.task = Some(cx.spawn(async move |this, cx| {
            let ask_target = target.clone();
            let got = queries.ask(move |r| QueryRequest::AlphaIndex(ask_target, r)).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.alpha.landed(epoch, target, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        }));
    }
}
