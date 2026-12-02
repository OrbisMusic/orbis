use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_types::{OrbisCommand, OrbisResponse, PlaybackPolicy};

impl OrbisApp {
    /// Starts acoustic 64-D Mel `Orbit Radio` through `OrbisCore` (`Accelerate` `cblas_sgemv`)
    /// with active playback protection (`EnqueueNext`).
    pub fn start_orbit_radio_from(&mut self, seed_id: &str) {
        let policy = if self.is_playing() { PlaybackPolicy::EnqueueNext } else { PlaybackPolicy::InterruptCurrent };
        let cmd = OrbisCommand::StartOrbitRadio { seed_track_id: seed_id.to_string(), limit: 15, policy };
        let loc = self.session.locale;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
            self.notify_toast(t(loc, "lens.toast_remote"));
            return;
        }
        self.audio.request(cmd, move |app, r, cx| {
            if let OrbisResponse::Snapshot(snap) = r {
                app.apply_queue_snapshot(&snap, cx);
                if policy == PlaybackPolicy::EnqueueNext {
                    app.notify_toast(t(loc, "lens.toast_queued"));
                } else {
                    app.toast_success(t(loc, "lens.toast_started"));
                }
            }
        });
    }
}

pub(super) fn lens_chip(
    id: String,
    label: String,
    active: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .px(p.px(11.0))
        .py(p.px(5.0))
        .rounded(p.r(999.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .text_size(p.text(12.0))
        .text_color(if active { p.accent } else { p.subtle })
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            this.invalidate_each(Dirty::lens(), cx);
        }))
        .into_any_element()
}
