use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{Bounds, Pixels, Point};
use orbis_control::enforce_safe_headroom;
use orbis_types::OrbisCommand;

#[inline]
pub(super) fn plot_metrics(
    bounds: Bounds<Pixels>,
    device_rate: u32,
    zoom: f32,
) -> (f32, f32, f32, f32, f32, f32) {
    let x0 = f32::from(bounds.origin.x) + 10.0 * zoom;
    let y0 = f32::from(bounds.origin.y) + 10.0 * zoom;
    let w = (f32::from(bounds.size.width) - 20.0 * zoom).max(4.0 * zoom);
    let h = (f32::from(bounds.size.height) - 28.0 * zoom).max(4.0 * zoom);
    let mid_y = y0 + h * 0.5;
    let max_f = (device_rate as f32 * 0.48).min(20_000.0).max(2_000.0);
    (x0, y0, w, h, mid_y, max_f)
}

impl OrbisApp {
    pub fn begin_peq_drag(&mut self, pos: Point<Pixels>) {
        let Some(bounds) = self.engine_ui.peq_bounds else {
            return;
        };
        let z = self.engine_ui.theme_metrics.zoom;
        let (x0, _, w, h, mid_y, max_f) = plot_metrics(bounds, self.audio.device_rate, z);
        let log_span = (max_f / 20.0).ln().max(1e-3);
        let (mx, my) = (f32::from(pos.x), f32::from(pos.y));

        let mut best: Option<(usize, f32)> = None;
        for (i, b) in self.session.dsp.bands.iter().enumerate() {
            let t =
                (((b.freq_hz as f32).clamp(20.0, max_f) / 20.0).ln() / log_span).clamp(0.0, 1.0);
            let bx = x0 + t * w;
            let by = mid_y - ((b.gain_db as f32).clamp(-15.0, 15.0) / 15.0) * (h * 0.46);
            let dist = (mx - bx).hypot(my - by);
            if best.is_none_or(|(_, d)| dist < d) {
                best = Some((i, dist));
            }
        }
        if let Some((idx, _)) = best {
            self.engine_ui.peq_selected_band = idx;
            self.engine_ui.peq_dragging_band = Some(idx);
            self.drag_peq_band_at(pos);
        }
    }

    pub fn drag_peq_band_at(&mut self, pos: Point<Pixels>) {
        let Some(idx) = self.engine_ui.peq_dragging_band else {
            return;
        };
        let Some(bounds) = self.engine_ui.peq_bounds else {
            return;
        };
        let z = self.engine_ui.theme_metrics.zoom;
        let (x0, _, w, h, mid_y, max_f) = plot_metrics(bounds, self.audio.device_rate, z);
        let tx = ((f32::from(pos.x) - x0) / w).clamp(0.0, 1.0);
        let freq = 20.0 * (max_f / 20.0).powf(tx);
        let gain = (((mid_y - f32::from(pos.y)) / (h * 0.46)) * 15.0).clamp(-15.0, 15.0);

        let mut cfg = self.session.dsp.clone();
        if let Some(band) = cfg.bands.get_mut(idx) {
            band.enabled = true;
            band.freq_hz = f64::from(freq).round().clamp(20.0, 20_000.0);
            band.gain_db = (f64::from(gain) * 2.0).round() / 2.0;
            cfg.preset_name = "Custom Matrix".into();
            enforce_safe_headroom(&mut cfg);
            if !cfg.is_identity() && self.is_dop_locked() {
                self.engine_ui.peq_dragging_band = None;
                self.toast_error(t(self.session.locale, "toast.dop_lock_dsp"));
                return;
            }
            self.session.dsp = cfg.clone();
            if self.remote_bridge.is_remote_client() {
                self.remote_bridge
                    .send_async(OrbisCommand::ApplyDsp { config: cfg });
            } else {
                self.sync_audio_dsp();
            }
        }
    }
}
