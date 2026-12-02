//! The expanded work: its tracks (read when it opens) and their performances, rebuilt only when the read lands again.

use super::logic::{Recording, work_recordings};
use crate::library_view::GroupTracks;
use crate::state::OrbisApp;
use std::cell::RefCell;
use std::rc::Rc;

pub(super) struct OpenWork {
    pub group: Rc<GroupTracks>,
    pub recordings: Rc<Vec<Recording>>,
}

type RecordingCache = Option<(String, u64, Rc<Vec<Recording>>)>;

thread_local! {
    static RECORDINGS: RefCell<RecordingCache> = const { RefCell::new(None) };
}

/// The work `key` once its tracks are read; renders run every playback frame, so its recordings are built once per read.
pub(super) fn open_work(app: &OrbisApp, key: &str) -> Option<OpenWork> {
    let group = Rc::clone(app.pages.work_group.get(key)?);
    let cached = RECORDINGS.with_borrow(|c| c.as_ref().filter(|(k, seq, _)| k == key && *seq == group.seq).map(|c| Rc::clone(&c.2)));
    let recordings = cached.unwrap_or_else(|| {
        let all: Vec<usize> = (0..group.tracks.len()).collect();
        let built = Rc::new(work_recordings(key, &group.tracks, &all, &app.classical_graph));
        RECORDINGS.set(Some((key.to_string(), group.seq, Rc::clone(&built))));
        built
    });
    Some(OpenWork { group, recordings })
}
