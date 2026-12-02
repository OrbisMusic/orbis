//! Rebuilds the mixes in the background from a bounded candidate read (`QueryRequest::MixCandidates`: the history, then one
//! page of likes, most played, best rated and newest), never from the whole library.
// Reads the local UTC offset through libc `localtime_r`: the `time` crate refuses it in multi-threaded processes.
#![allow(unsafe_code)]

use super::{DAY, MixInputs, build_mixes, day_slot};
use crate::album_logic::AlbumDates;
use crate::region_views::Dirty;
use gpui::Context;
use orbis_types::{QueryRequest, Track};
use std::collections::HashMap;

/// Offset of the local time zone from UTC, in seconds (0 if it cannot be read).
pub(super) fn local_utc_offset_secs(now_unix: u64) -> i64 {
    #[repr(C)]
    struct Tm {
        ints: [i32; 9],
        gmtoff: i64,
        zone: *const u8,
    }
    unsafe extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let t = now_unix as i64;
    let mut tm = Tm { ints: [0; 9], gmtoff: 0, zone: std::ptr::null() };
    // SAFETY: `Tm` matches the BSD/glibc `struct tm` layout; `localtime_r` is thread-safe and only writes into `tm`.
    if unsafe { localtime_r(&t, &mut tm) }.is_null() { 0 } else { tm.gmtoff }
}

impl crate::state::OrbisApp {
    /// Rebuilds the mixes when the library, the day or the language changed (or a mix was refreshed). Called every
    /// frame; cheap when nothing did. The candidates are read on a catalog reader and ranked on a background thread;
    /// the current mixes stay until the new ones land.
    pub fn refresh_mixes(&mut self, cx: &mut Context<'_, Self>) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let offset = local_utc_offset_secs(now);
        let local = now.saturating_add_signed(offset);
        let stamp = (self.tracks_rev, local / DAY, day_slot(local), self.session.locale);
        if self.mixes_stamp == Some(stamp) {
            return;
        }
        self.mixes_stamp = Some(stamp);
        let queries = self.queries.clone();
        let (liked, ratings, history) = (self.session.liked.clone(), self.session.ratings.clone(), self.session.play_history.clone());
        let (nonces, locale) = (self.session.mix_nonces.clone(), self.session.locale);
        let played: Vec<String> = history.iter().map(|h| h.track_id.clone()).collect();
        cx.spawn(async move |this, cx| {
            // A failed read keeps the current mixes until the next change.
            let Some(pool) = queries.ask(|r| QueryRequest::MixCandidates(played, r)).await else { return };
            let nonces_used = nonces.clone();
            let built = cx
                .background_executor()
                .spawn(async move {
                    let (mut dates, mut measured) = (AlbumDates::new(), HashMap::new());
                    let tracks: Vec<Track> = pool
                        .into_iter()
                        .map(|c| {
                            dates.insert(c.track.id.clone(), (c.row, c.year, 0));
                            measured.insert(c.track.id.clone(), (c.bpm, None));
                            c.track
                        })
                        .collect();
                    build_mixes(&MixInputs {
                        tracks: &tracks,
                        liked: &liked,
                        ratings: &ratings,
                        history: &history,
                        dates: &dates,
                        measured: &measured,
                        now_unix: now,
                        utc_offset_secs: offset,
                        nonces: &nonces,
                        locale,
                    })
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                // A newer build (another day, library, language or refresh) owns the mixes now.
                if app.mixes_stamp != Some(stamp) || app.session.mix_nonces != nonces_used {
                    return;
                }
                // A library too small for any mix keeps the bundled demo mixes.
                if !built.is_empty() || app.mixes.iter().any(|m| !m.key.starts_with("seed:")) {
                    app.mixes = built;
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }
}
