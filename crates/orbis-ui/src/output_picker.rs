use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, Transformation, div,
    point, prelude::*, px, radians, rgba,
};
use orbis_types::AudioTargetInfo;
use std::f32::consts::PI;
use std::time::Instant;

const EXPAND_SECS: f32 = 0.24;
const COLLAPSE_SECS: f32 = 0.19;
const ROW_H: f32 = 44.0;
const ROW_GAP: f32 = 3.0;
const HEADER_H: f32 = 34.0;
const TRAY_PAD_Y: f32 = 12.0;
const MAX_VISIBLE_ROWS: usize = 4;

pub struct OutputPickerState {
    pub open: bool,
    from: f32,
    pub progress: f32,
    started_at: Instant,
    pub devices: Vec<AudioTargetInfo>,
}

impl Default for OutputPickerState {
    fn default() -> Self { Self::new() }
}

impl OutputPickerState {
    pub fn new() -> Self {
        Self { open: false, from: 0.0, progress: 0.0, started_at: Instant::now(), devices: Vec::new() }
    }

    pub fn set_open(&mut self, open: bool, devices: Option<Vec<AudioTargetInfo>>) {
        if let Some(list) = devices { self.devices = list; }
        if self.open == open { return; }
        let (cur, _) = self.eval_at(Instant::now());
        self.from = cur;
        self.progress = cur;
        self.open = open;
        self.started_at = Instant::now();
    }

    pub fn step(&mut self) -> (f32, bool) {
        let (val, animating) = self.eval_at(Instant::now());
        self.progress = val;
        (val, animating)
    }

    fn eval_at(&self, now: Instant) -> (f32, bool) {
        let target = if self.open { 1.0 } else { 0.0 };
        let dist = (target - self.from).abs();
        if dist < 1e-4 {
            return (target, false);
        }
        let dur = ((if self.open { EXPAND_SECS } else { COLLAPSE_SECS }) * dist).max(0.08);
        let raw = (now.saturating_duration_since(self.started_at).as_secs_f32() / dur).clamp(0.0, 1.0);
        let eased = if self.open { 1.0 - (1.0 - raw).powi(4) } else { 1.0 - (1.0 - raw).powi(3) };
        ((self.from + (target - self.from) * eased).clamp(0.0, 1.0), raw < 1.0)
    }
}

fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

pub(crate) fn device_icon(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("airpod") || lower.contains("headphone") || lower.contains("earpod") || lower.contains("buds") || lower.contains("beats") || lower.contains("wh-") || lower.contains("wf-") {
        "headphones"
    } else if lower.contains("display") || lower.contains("hdmi") || lower.contains("monitor") || lower.contains("apple tv") || lower.contains("airplay") {
        "monitor"
    } else {
        "speaker"
    }
}

fn device_meta(dev: &AudioTargetInfo) -> String {
    let khz = format!("{:.1} kHz", f64::from(dev.nominal_rate) / 1000.0);
    if dev.dop_capable { format!("{khz} · DoP") } else if dev.integer_mode { format!("{khz} · INT") } else { format!("{khz} · CoreAudio") }
}

fn other_output_devices<'a>(devices: &'a [AudioTargetInfo], active_name: &str) -> Vec<&'a AudioTargetInfo> {
    devices.iter().filter(|d| !d.name.eq_ignore_ascii_case(active_name)).collect()
}

fn render_device_row(idx: usize, dev: &AudioTargetInfo, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let dev_name = dev.name.clone();
    div()
        .id(SharedString::from(format!("out-dev-{idx}")))
        .h(px(ROW_H)).w_full().px(px(9.0)).rounded(px(9.0))
        .bg(rgba(0x00000000))
        .border_1().border_color(rgba(0x00000000))
        .flex().items_center().gap(px(9.0)).cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(div().size(px(28.0)).rounded(px(7.0)).flex_shrink_0().bg(p.card_glass).flex().items_center().justify_center().child(icon_svg(device_icon(&dev.name), 14.5, p.subtle)))
        .child(
            div()
                .flex_1().min_w(px(0.0)).flex().flex_col().gap(px(1.0))
                .child(div().text_size(px(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.nav_ink).truncate().child(dev.name.clone()))
                .child(div().text_size(px(10.3)).text_color(p.muted).truncate().child(device_meta(dev))),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.select_output_device(&dev_name);
            cx.notify();
        }))
        .into_any_element()
}

pub fn render_output_picker(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let t_anim = app.output_picker.progress;
    let open = app.output_picker.open;
    let expanded = t_anim > 0.002;
    let rest_bg = if app.session.slots.sidebar_blur { p.card_glass } else { p.card };
    let card_w = (app.layout.sidebar_w - 28.0).max(160.0);
    let others = other_output_devices(&app.output_picker.devices, &app.audio.device_name);
    let visible = others.len().clamp(1, MAX_VISIBLE_ROWS);
    let tray_h = HEADER_H + visible as f32 * ROW_H + visible.saturating_sub(1) as f32 * ROW_GAP + TRAY_PAD_Y + 1.0;
    let content_alpha = ((t_anim - 0.14) / 0.86).clamp(0.0, 1.0);
    let active_rate = format!("{:.1} kHz", f64::from(app.audio.device_rate) / 1000.0);

    let anchor_row = div()
        .id("zone-card")
        .w_full().h(px(54.0)).px(px(11.0))
        .flex().items_center().gap(px(10.0)).cursor_pointer()
        .when(expanded, |el| el.hover(|s| s.bg(p.active_glass)))
        .child(div().size(px(32.0)).rounded(px(8.0)).bg(p.active_glass).flex().items_center().justify_center().flex_shrink_0().child(icon_svg(device_icon(&app.audio.device_name), 17.0, p.accent)))
        .child(
            div()
                .flex_1().min_w(px(0.0)).flex().flex_col().gap(px(2.0))
                .child(
                    div()
                        .flex().items_center().gap(px(5.0))
                        .child(div().text_size(px(10.8)).text_color(p.muted).child(t(loc, "nav.audio_output")))
                        .when(expanded, |el| el.child(div().text_size(px(10.2)).text_color(p.accent).opacity(content_alpha).child(format!("· {active_rate}")))),
                )
                .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(app.audio.device_name.clone())),
        )
        .child(icon_svg("chevron-up", 14.0, if t_anim > 0.5 { p.accent } else { p.muted }).with_transformation(Transformation::rotate(radians(t_anim * PI))))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_output_picker();
            cx.notify();
        }));

    let mut card = div()
        .id("output-morph-card")
        .absolute().left(px(14.0)).bottom(px(app.layout.player_h + 14.0)).w(px(card_w))
        .rounded(px(12.0 + 2.0 * t_anim)).overflow_hidden()
        .bg(lerp_rgba(rest_bg, p.modal, t_anim))
        .border_1().border_color(lerp_rgba(p.edge, p.badge_border, t_anim))
        .flex().flex_col()
        .when(!expanded, |el| el.hover(|s| s.bg(p.active_glass).border_color(p.accent)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    if expanded {
        let rows: Vec<_> = if others.is_empty() {
            vec![
                div()
                    .h(px(ROW_H)).w_full().px(px(10.0)).flex().items_center()
                    .text_size(px(11.6)).text_color(p.muted)
                    .child(t(loc, "output.no_other"))
                    .into_any_element(),
            ]
        } else {
            others.iter().enumerate().map(|(i, d)| render_device_row(i, d, p, cx)).collect()
        };
        let tray = div()
            .w_full().h(px(tray_h * t_anim)).overflow_hidden()
            .flex().flex_col().justify_end()
            .child(
                div()
                    .w_full().h(px(tray_h)).flex_shrink_0().flex().flex_col()
                    .opacity(content_alpha).pt(px((1.0 - t_anim) * 8.0))
                    .child(
                        div()
                            .h(px(HEADER_H)).px(px(12.0)).pt(px(4.0))
                            .flex().items_center().justify_between()
                            .child(div().text_size(px(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "nav.audio_output").to_uppercase()))
                            .when(!others.is_empty(), |el| {
                                el.child(div().px(px(5.5)).py(px(1.0)).rounded(px(999.0)).bg(p.badge_bg).text_size(px(9.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(others.len().to_string()))
                            }),
                    )
                    .child(div().id("output-device-list").flex_1().min_h(px(0.0)).overflow_y_scroll().px(px(7.0)).py(px(5.0)).flex().flex_col().gap(px(ROW_GAP)).children(rows))
                    .child(div().mx(px(11.0)).h(px(1.0)).bg(p.row_border)),
            );
        let shadow_hi: Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.34 * t_anim }.into();
        let shadow_lo: Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.16 * t_anim }.into();
        card = card
            .shadow(vec![
                BoxShadow { color: shadow_hi, offset: point(px(0.0), px(-8.0 * t_anim)), blur_radius: px(24.0 * t_anim), spread_radius: px(-2.0) },
                BoxShadow { color: shadow_lo, offset: point(px(0.0), px(2.0)), blur_radius: px(8.0 * t_anim), spread_radius: px(0.0) },
            ])
            .child(tray);
    }
    card = card.child(anchor_row);

    if open {
        div()
            .id("output-picker-backdrop")
            .absolute().inset_0()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.close_output_picker();
                cx.notify();
            }))
            .child(card)
            .into_any_element()
    } else {
        card.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn expand_collapse_and_midflight_reversal_stay_continuous() {
        let mut st = OutputPickerState::new();
        assert_eq!(st.step(), (0.0, false));
        st.set_open(true, Some(vec![AudioTargetInfo::default()]));
        let (mid, animating) = st.eval_at(st.started_at + Duration::from_millis(80));
        assert!(animating && mid > 0.2 && mid < 0.99);
        st.started_at -= Duration::from_millis(80);
        st.set_open(false, None);
        assert!(st.from > 0.2 && st.from < 0.99);
        assert_eq!(st.eval_at(st.started_at + Duration::from_millis(300)), (0.0, false));
        assert_eq!(device_icon("AirPods Pro"), "headphones");
        assert_eq!(device_icon("Studio Display"), "monitor");
        assert_eq!(device_icon("MacBook Air Speakers"), "speaker");
        let list = vec![
            AudioTargetInfo { name: "MacBook Air Speakers".into(), ..Default::default() },
            AudioTargetInfo { name: "Microsoft Teams Audio".into(), ..Default::default() },
        ];
        let others = other_output_devices(&list, "macbook air speakers");
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].name, "Microsoft Teams Audio");
        assert!(other_output_devices(&list[..1], "MacBook Air Speakers").is_empty());
    }
}
