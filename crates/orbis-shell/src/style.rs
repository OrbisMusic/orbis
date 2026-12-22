use orbis_deck::SemanticColors;
use serde::{Deserialize, Deserializer, Serialize};

/// Linear background gradient matching `bg_gradient(from, to, angle?)`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GradientSpec {
    pub from: String,
    pub to: String,
    pub angle: Option<f32>,
}

/// One shadow of an element.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShadowLayer {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Option<String>,
}

/// Sizes given as a percentage of the parent; each wins over the same field in points.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PercentSpec {
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub min_w: Option<f32>,
    pub min_h: Option<f32>,
    pub max_w: Option<f32>,
    pub max_h: Option<f32>,
    pub flex_basis: Option<f32>,
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
}

/// Declarative GPUI-compatible style properties for a [`crate::UiNodeSpec`] element.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct StyleSpec {
    // Flex and sizing
    pub flex: Option<bool>,
    pub flex_1: Option<bool>,
    pub flex_dir: Option<String>,
    pub flex_wrap: Option<bool>,
    pub flex_shrink: Option<f32>,
    pub flex_grow: Option<f32>,
    pub flex_basis: Option<f32>,
    pub percent: Option<Box<PercentSpec>>,
    /// Width divided by height.
    pub aspect: Option<f32>,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub w_full: Option<bool>,
    pub h_full: Option<bool>,
    pub size_full: Option<bool>,
    pub min_w: Option<f32>,
    pub min_h: Option<f32>,
    pub max_w: Option<f32>,
    pub max_h: Option<f32>,
    pub items: Option<String>,
    pub justify: Option<String>,
    /// This element's own `items`.
    pub align_self: Option<String>,
    pub gap: Option<f32>,
    pub gap_x: Option<f32>,
    pub gap_y: Option<f32>,
    pub grid_cols: Option<u16>,
    pub grid_rows: Option<u16>,
    pub col_span: Option<u16>,
    pub row_span: Option<u16>,

    // Spacing
    pub p: Option<f32>,
    pub px: Option<f32>,
    pub py: Option<f32>,
    pub pt: Option<f32>,
    pub pb: Option<f32>,
    pub pl: Option<f32>,
    pub pr: Option<f32>,
    pub m: Option<f32>,
    pub mx: Option<f32>,
    pub my: Option<f32>,
    pub mt: Option<f32>,
    pub mb: Option<f32>,
    pub ml: Option<f32>,
    pub mr: Option<f32>,

    // Visuals
    pub bg: Option<String>,
    pub gradient: Option<GradientSpec>,
    pub border: Option<f32>,
    pub border_t: Option<f32>,
    pub border_b: Option<f32>,
    pub border_l: Option<f32>,
    pub border_r: Option<f32>,
    pub border_dashed: Option<bool>,
    pub border_color: Option<String>,
    pub rounded: Option<f32>,
    pub rounded_tl: Option<f32>,
    pub rounded_tr: Option<f32>,
    pub rounded_bl: Option<f32>,
    pub rounded_br: Option<f32>,
    pub rounded_full: Option<bool>,
    /// `sm`, `md`, `lg`, `xl` or `none`.
    pub shadow: Option<String>,
    pub shadows: Vec<ShadowLayer>,
    pub opacity: Option<f32>,
    /// Degrees, clockwise; icons, pictures, drawings and covers only.
    pub rotate: Option<f32>,
    /// Icons, pictures, drawings and covers only.
    pub scale: Option<f32>,

    // Typography
    pub text_size: Option<f32>,
    #[serde(deserialize_with = "deserialize_opt_font_weight")]
    pub font_weight: Option<String>,
    pub text_color: Option<String>,
    pub font_family: Option<String>,
    pub truncate: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub line_through: Option<bool>,
    pub nowrap: Option<bool>,
    pub text_align: Option<String>,
    /// In multiples of the text size.
    pub line_height: Option<f32>,
    /// Most lines shown.
    pub line_clamp: Option<u16>,

    // Overflow, positioning, and cursor
    pub overflow: Option<String>,
    pub position: Option<String>,
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
    pub cursor: Option<String>,

    // Hover style override
    pub hover: Option<Box<StyleSpec>>,
    /// Style while the element is pressed
    pub active: Option<Box<StyleSpec>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum FontWeightRepr {
    Text(String),
    Int(u64),
    Float(f64),
}

fn deserialize_opt_font_weight<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<FontWeightRepr>::deserialize(deserializer)?;
    Ok(opt.map(|repr| match repr {
        FontWeightRepr::Text(s) => s,
        FontWeightRepr::Int(n) => n.to_string(),
        FontWeightRepr::Float(f) => f.to_string(),
    }))
}

/// Resolves a semantic color token (e.g. `"surface"` or `"$surface"`) against `palette`,
/// returning literal color strings (e.g. `"#ff00aa"`) unchanged.
#[must_use]
pub fn resolve_color<'a>(value: &'a str, palette: &'a SemanticColors) -> &'a str {
    let key = value.strip_prefix('$').unwrap_or(value);
    match key {
        "canvas" => &palette.canvas,
        "rail" => &palette.rail,
        "rail_glass" => &palette.rail_glass,
        "player" => &palette.player,
        "surface" => &palette.surface,
        "raised" => &palette.raised,
        "card" => &palette.card,
        "modal" => &palette.modal,
        "hover" => &palette.hover,
        "active_bg" => &palette.active_bg,
        "active_glass" => &palette.active_glass,
        "ink" => &palette.ink,
        "nav_ink" => &palette.nav_ink,
        "subtle" => &palette.subtle,
        "muted" => &palette.muted,
        "dim" => &palette.dim,
        "edge" => &palette.edge,
        "hairline" => &palette.hairline,
        "row_border" => &palette.row_border,
        "accent" => &palette.accent,
        "accent_ink" => &palette.accent_ink,
        "primary_btn" => &palette.primary_btn,
        "primary_ink" => &palette.primary_ink,
        "badge_bg" => &palette.badge_bg,
        "badge_border" => &palette.badge_border,
        "play_btn_bg" => &palette.play_btn_bg,
        "play_btn_ink" => &palette.play_btn_ink,
        "wave_idle" => &palette.wave_idle,
        "vol_track" => &palette.vol_track,
        "danger" => &palette.danger,
        "warning" => &palette.warning,
        "success" => &palette.success,
        "backdrop" => &palette.backdrop,
        _ => value,
    }
}
