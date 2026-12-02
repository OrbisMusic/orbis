use crate::settings::{segment_btn, segment_group};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::AnyElement;

pub(super) fn secs_ctrl(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<'_, OrbisApp>) -> AnyElement {
    let secs_now = app.session.visualizer_secs;
    segment_group(
        [10_u16, 20, 30, 60]
            .into_iter()
            .map(|s| {
                segment_btn(
                    format!("set-viz-secs-{s}"),
                    format!("{s}s"),
                    secs_now == s,
                    p,
                    move |a, _| {
                        a.session.visualizer_secs = s;
                        a.persist();
                    },
                    cx,
                )
            })
            .collect(),
        p,
    )
}
