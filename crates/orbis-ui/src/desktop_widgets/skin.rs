//! Per-skin look of a widget card. Sizes are fixed points: widget windows ignore the app's UI zoom.

use super::model::WidgetSkin;
use crate::theme::Palette;
use gpui::{AnyElement, BoxShadow, Hsla, IntoElement, ParentElement, Rgba, Styled, div, linear_color_stop, linear_gradient, point, px, rgb, rgba};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterStyle {
    Bars,
    Needle,
    NeonBars,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinTokens {
    pub radius: f32,
    pub meter: MeterStyle,
}

pub fn skin_tokens(skin: WidgetSkin) -> SkinTokens {
    match skin {
        WidgetSkin::Glass => SkinTokens { radius: 22.0, meter: MeterStyle::Bars },
        WidgetSkin::Analog => SkinTokens { radius: 10.0, meter: MeterStyle::Needle },
        WidgetSkin::Neon => SkinTokens { radius: 18.0, meter: MeterStyle::NeonBars },
    }
}

/// Text and accent colors a widget body draws with.
#[derive(Debug, Clone, Copy)]
pub struct Ink {
    pub ink: Rgba,
    pub subtle: Rgba,
    pub accent: Rgba,
    pub track: Rgba,
}

pub fn ink(skin: WidgetSkin, p: &Palette, light: bool) -> Ink {
    match skin {
        WidgetSkin::Glass if light => Ink { ink: rgb(0x16161a), subtle: rgba(0x16161aa6), accent: p.accent, track: rgba(0x0000001f) },
        WidgetSkin::Glass => Ink { ink: rgb(0xffffff), subtle: rgba(0xffffffa8), accent: p.accent, track: rgba(0xffffff33) },
        WidgetSkin::Analog => Ink { ink: rgb(0xf4e7c5), subtle: rgba(0xf4e7c599), accent: rgb(0xe0a85a), track: rgba(0xf4e7c52e) },
        WidgetSkin::Neon => Ink { ink: rgb(0xe8ecff), subtle: rgba(0xe8ecff8c), accent: rgb(0x7ef0ff), track: rgba(0x7ef0ff26) },
    }
}

fn shadow(a: f32, y: f32, blur: f32) -> BoxShadow {
    let c: Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a }.into();
    BoxShadow { color: c, offset: point(px(0.0), px(y)), blur_radius: px(blur), spread_radius: px(0.0) }
}

/// Card surface for `skin`; `glow` is the current cover color (Glass tints toward it).
pub fn card(skin: WidgetSkin, light: bool, glow: Option<Rgba>, lifted: bool, body: impl IntoElement) -> AnyElement {
    let t = skin_tokens(skin);
    let base = div().size_full().relative().overflow_hidden().rounded(px(t.radius));
    let el = match skin {
        WidgetSkin::Glass => {
            let fill = if light { rgba(0xffffff8c) } else { rgba(0x1c1c2299) };
            let rim = if light { rgba(0xffffffd9) } else { rgba(0xffffff38) };
            let mut el = base.bg(fill).border_1().border_color(rim);
            if let Some(g) = glow {
                let g = Rgba { a: if light { 0.22 } else { 0.38 }, ..g };
                el = el.child(div().absolute().top_0().left_0().right_0().bottom_0().rounded(px(t.radius)).bg(linear_gradient(
                    135.0,
                    linear_color_stop(g, 0.0),
                    linear_color_stop(Rgba { a: 0.0, ..g }, 0.85),
                )));
            }
            el.child(div().absolute().top_0().left(px(t.radius)).right(px(t.radius)).h(px(1.0)).bg(rgba(0xffffff66)))
        }
        WidgetSkin::Analog => base
            .bg(linear_gradient(180.0, linear_color_stop(rgb(0x2b2118), 0.0), linear_color_stop(rgb(0x1a130d), 1.0)))
            .border_2()
            .border_color(rgb(0x8a6a3a))
            .child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .left(px(3.0))
                    .right(px(3.0))
                    .bottom(px(3.0))
                    .rounded(px(t.radius - 3.0))
                    .border_1()
                    .border_color(rgba(0xc9a35f33)),
            ),
        WidgetSkin::Neon => base.bg(rgb(0x05060a)).border_1().border_color(rgba(0x7b5cff59)).child(
            div().absolute().top_0().left(px(t.radius)).right(px(t.radius)).h(px(1.0)).bg(linear_gradient(
                90.0,
                linear_color_stop(rgba(0x7ef0ff00), 0.0),
                linear_color_stop(rgba(0x7ef0ffaa), 0.5),
            )),
        ),
    };
    let el = if lifted { el.shadow(vec![shadow(0.35, 10.0, 24.0)]) } else { el };
    el.child(div().absolute().top_0().left_0().right_0().bottom_0().child(body)).into_any_element()
}
