//! Widget bodies. Each kind draws from a read-only `OrbisApp` and acts through the app entity.

pub mod album_wall;
pub mod fidelity;
pub mod lyrics;
pub mod now_playing;
pub mod orbit_radio;
pub mod spectrum;
pub mod up_next;
pub mod vu;

use super::model::{WidgetKind, WidgetSkin, WidgetSpec, WidgetSize};
use super::skin::Ink;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, App, ClickEvent, Entity, Window};
use orbis_types::MeterTapSnapshot;

pub struct WidgetCtx<'a> {
    pub app: &'a OrbisApp,
    pub handle: Entity<OrbisApp>,
    pub spec: &'a WidgetSpec,
    pub skin: WidgetSkin,
    pub p: Palette,
    pub ink: Ink,
    pub light: bool,
    pub meter: MeterTapSnapshot,
    /// VU-ballistics-smoothed peak dB per channel.
    pub vu_db: [f32; 2],
    pub hovered: bool,
    pub w: f32,
    pub h: f32,
}

impl WidgetCtx<'_> {
    pub fn size(&self) -> WidgetSize { self.spec.size }
    pub fn opt(&self, key: &str) -> Option<&str> { self.spec.opts.get(key).map(String::as_str) }

    /// Click handler that runs `f` on the app and repaints every window.
    pub fn act(&self, f: impl Fn(&mut OrbisApp) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let h = self.handle.clone();
        move |_, _, cx| h.update(cx, |app, cx| {
            f(app);
            if std::mem::take(&mut app.desktop_widgets.resync) { app.sync_desktop_widgets(cx); }
            app.apply_widget_edit(cx);
            cx.notify();
        })
    }
}

pub fn render(ctx: &WidgetCtx) -> AnyElement {
    match ctx.spec.kind {
        WidgetKind::NowPlaying => now_playing::render(ctx),
        WidgetKind::Vu => vu::render(ctx),
        WidgetKind::Spectrum => spectrum::render(ctx),
        WidgetKind::Lyrics => lyrics::render(ctx),
        WidgetKind::UpNext => up_next::render(ctx),
        WidgetKind::Fidelity => fidelity::render(ctx),
        WidgetKind::OrbitRadio => orbit_radio::render(ctx),
        WidgetKind::AlbumWall => album_wall::render(ctx),
    }
}

/// Only meter kinds repaint every frame, and only while audio plays and the widget can be seen.
pub fn widget_wants_frame(kind: WidgetKind, playing: bool, occluded: bool, transient: bool) -> bool {
    transient || (playing && kind.is_meter() && !occluded)
}
