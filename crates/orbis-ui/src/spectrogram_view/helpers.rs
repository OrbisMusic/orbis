use super::*;

pub(super) fn claims_of(t: &orbis_types::Track) -> Claims {
    Claims { sample_rate: t.sample_rate, bit_depth: t.bit_depth, is_lossy: t.is_lossy, is_dsd: t.is_dsd }
}

/// Locale key for a finding's badge.
pub(crate) fn finding_key(f: &Finding) -> &'static str {
    match f {
        Finding::Upsampled { .. } => "spectrogram.verdict.upsampled",
        Finding::LossyOrigin { .. } => "spectrogram.verdict.lossy",
        Finding::Padded16Bit => "spectrogram.verdict.padded16",
        Finding::Consistent => "spectrogram.verdict.consistent",
    }
}

/// The 22.05 kHz "upsampled CD" edge only means something for PCM above 44.1 kHz (DSD tops out at 44.1 kHz here).
pub(crate) fn show_cd_edge(sample_rate: u32, is_dsd: bool) -> bool {
    sample_rate > 44_100 && !is_dsd
}

pub(crate) fn freq_ticks_khz(nyquist_hz: u32) -> Vec<u32> {
    let step = match nyquist_hz {
        0..=24_000 => 5,
        24_001..=48_000 => 10,
        _ => 20,
    };
    (0..).step_by(step).take_while(|k| k * 1000 < nyquist_hz).collect()
}

/// Inferno-like stops (dark purple → orange → pale yellow), linearly interpolated.
pub(super) const STOPS: [[u8; 3]; 8] = [[0, 0, 4], [40, 11, 84], [101, 21, 110], [159, 42, 99], [212, 72, 66], [245, 125, 21], [250, 193, 39], [252, 255, 164]];

pub(super) fn lut(v: u8) -> [u8; 3] {
    let x = f32::from(v) / 255.0 * (STOPS.len() - 1) as f32;
    let i = (x as usize).min(STOPS.len() - 2);
    let f = x - i as f32;
    std::array::from_fn(|c| (f32::from(STOPS[i][c]) * (1.0 - f) + f32::from(STOPS[i + 1][c]) * f).round() as u8)
}

/// RGBA, width = cols, height = rows, highest frequency on the top row.
pub(crate) fn colorize(s: &Spectrogram) -> image::RgbaImage {
    let table: [[u8; 3]; 256] = std::array::from_fn(|v| lut(v as u8));
    image::RgbaImage::from_fn(s.cols as u32, s.rows as u32, |x, y| {
        let [r, g, b] = table[usize::from(s.at(x as usize, s.rows - 1 - y as usize))];
        image::Rgba([r, g, b, 255])
    })
}

thread_local! {
    /// Painted sprites by spectrogram identity; tiny cap because each is ~2.4 MB in RAM and in the atlas.
    static IMAGES: RefCell<Vec<(Arc<Spectrogram>, Arc<RenderImage>)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn sprite(s: &Arc<Spectrogram>, window: &mut Window) -> Arc<RenderImage> {
    IMAGES.with(|c| {
        let mut c = c.borrow_mut();
        // Holding the Arc keeps its address from being reused by a later spectrogram.
        if let Some((_, img)) = c.iter().find(|(k, _)| Arc::ptr_eq(k, s)) {
            return img.clone();
        }
        let mut px = colorize(s);
        // GPUI sprites are BGRA (see cover.rs).
        for p in px.pixels_mut() {
            p.0.swap(0, 2);
        }
        let img = Arc::new(RenderImage::new([image::Frame::new(px)]));
        if c.len() >= 2 {
            let (_, old) = c.remove(0);
            let _ = window.drop_image(old);
        }
        c.push((s.clone(), img.clone()));
        img
    })
}

pub(super) fn mmss(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

pub(super) const DRAWER_H: f32 = 400.0;
pub(super) const PLOT_H: f32 = 252.0;
pub(super) const AMBER: u32 = 0xf59e0b;

pub(super) fn hline(window: &mut Window, x0: f32, w: f32, y: f32, color: Rgba) {
    let mut x = x0;
    while x < x0 + w {
        window.paint_quad(fill(Bounds { origin: point(px(x), px(y)), size: size(px(6.0), px(1.0)) }, color));
        x += 10.0;
    }
}

pub(super) fn badge(text: String, color: Rgba, p: Palette) -> gpui::Div {
    div()
        .h(p.px(24.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .flex_shrink_0()
        .bg(Rgba { a: 0.14, ..color })
        .border(p.bw())
        .border_color(Rgba { a: 0.55, ..color })
        .text_size(p.text(11.2))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(text)
}
