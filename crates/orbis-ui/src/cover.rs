use cache::{CoverSrc, rounded_cover};
use gpui::{AnyElement, Corners, IntoElement, Pixels, SharedString, Styled};
use orbis_shell::SvgMarkup;
use std::borrow::Cow;
use std::path::{Path as FsPath, PathBuf};

mod cache;
#[cfg(test)]
mod tests;
mod thumbs;

/// How a picture is turned (clockwise) and scaled about its middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub degrees: f32,
    pub scale: f32,
}

impl Default for Turn {
    fn default() -> Self {
        Self { degrees: 0.0, scale: 1.0 }
    }
}

/// How a picture fills a box of another shape.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Fit {
    /// Cut to the box.
    #[default]
    Cover,
    /// Whole, with room around it.
    Contain,
    /// Stretched.
    Fill,
}

/// How a picture is shown.
#[derive(Debug, Clone, Copy, Default)]
pub struct Look {
    pub radii: Corners<Pixels>,
    pub fit: Fit,
    pub turn: Turn,
    /// A turned picture is never grey.
    pub grayscale: bool,
}

const COVER_GRADIENTS: &[(u32, u32)] = &[
    (0xddd6ee, 0xeae5f6),
    (0xd2e5de, 0xe2efe9),
    (0xedd9d1, 0xf5e7e1),
    (0xd3e1f0, 0xe3ecf6),
    (0xebd7e2, 0xf4e6ee),
    (0xd8e6d7, 0xe6f0e5),
    (0xebe0d0, 0xf4ece0),
    (0xd6dfe8, 0xe5ebf1),
    (0xe4d7e8, 0xefe6f2),
    (0xd0e6e9, 0xe1f0f2),
    (0xeee0d1, 0xf6ece1),
    (0xd8dcf0, 0xe7eaf7),
    (0xe0e8d5, 0xecf1e4),
    (0xebd9d9, 0xf4e7e7),
    (0xe1d8ee, 0xede7f5),
    (0xd3e6e4, 0xe3f0ef),
];

const ANGLES: &[f32] = &[125.0, 135.0, 145.0, 160.0];

pub fn invalidate_paths(paths: &[PathBuf]) {
    cache::invalidate_sources(paths);
}

pub fn cover_palette(seed: &str) -> (u32, u32, f32) {
    let h = orbis_types::fnv1a(seed.as_bytes());
    let (c1, c2) = COVER_GRADIENTS[(h as usize) % COVER_GRADIENTS.len()];
    let angle = ANGLES[((h >> 16) as usize) % ANGLES.len()];
    (c1, c2, angle)
}

/// Card covers rarely exceed 300pt; heroes are ~1600pt wide but only show a thin band.
const PATTERN_SIDE: u32 = 640;
const HERO_PATTERN_SIDE: u32 = 1280;

fn pattern_src(seed: &str, side: u32) -> CoverSrc {
    let (accent, canvas) = crate::cover_pattern::tint();
    CoverSrc::Pattern { idx: crate::cover_pattern::pattern_index(seed), accent, canvas, side }
}

/// Renders editorial photography for a known music genre, falling back to track artwork or gradient cover.
pub fn render_genre_cover(genre_name: &str, fallback_cover: Option<&FsPath>, seed: &str, radius: Pixels) -> AnyElement {
    if let Some(asset_path) = crate::genre_art::genre_asset_path(genre_name) {
        return rounded_cover(CoverSrc::Asset(asset_path), Corners::all(radius), false).size_full().into_any_element();
    }
    // Album-art fallback is desaturated to match the black-and-white genre photography.
    cover_fill(fallback_cover, seed, radius, true)
}

/// Renders either the `vImage`-cached 320px thumbnail or a deterministic generated pattern in the theme accent.
pub fn render_cover_fill(cover_path: Option<&FsPath>, seed: &str, radius: Pixels) -> AnyElement {
    cover_fill(cover_path, seed, radius, false)
}

/// Pattern seed for a track: its album, so every track of an album (and the album card, keyed by the same
/// `cluster_key`) shows the same art. Untagged singles have no album and keep their own.
pub fn track_cover_seed(tr: &orbis_types::Track) -> Cow<'_, str> {
    if tr.has_album() { Cow::Owned(tr.cluster_key()) } else { Cow::Borrowed(&tr.id) }
}

/// A track's cover, or its album's pattern when it has none.
pub fn render_track_cover(tr: &orbis_types::Track, radius: Pixels) -> AnyElement {
    match &tr.cover_path {
        Some(path) => render_cover_fill(Some(path), "", radius),
        None => render_cover_fill(None, &track_cover_seed(tr), radius),
    }
}

fn cover_fill(cover_path: Option<&FsPath>, seed: &str, radius: Pixels, grayscale: bool) -> AnyElement {
    let src = match cover_path.and_then(|p| crate::thumb_cache::resolve_thumbnail(p, false)) {
        Some(path) => CoverSrc::File(path),
        None => pattern_src(seed, PATTERN_SIDE),
    };
    rounded_cover(src, Corners::all(radius), grayscale).size_full().into_any_element()
}

/// A mod's picture file. `None` until its thumbnail is there.
pub fn render_cover_image(path: PathBuf, look: Look) -> Option<AnyElement> {
    // Scaled off the UI thread like every cover: a mod's path is never opened or decoded during paint.
    let thumb = crate::thumb_cache::resolve_thumbnail(&path, true)?;
    Some(cache::picture(CoverSrc::File(thumb), look).size_full().into_any_element())
}

/// The cover of `track` as a mod shows it; the pattern when there is no track or it has none.
pub fn render_mod_cover(track: Option<&orbis_types::Track>, look: Look) -> AnyElement {
    let thumb = track.and_then(|t| crate::thumb_cache::resolve_thumbnail(t.cover_path.as_deref()?, false));
    let src = match (thumb, track) {
        (Some(path), _) => CoverSrc::File(path),
        // A cover still on its way shows the pattern every other list shows meanwhile.
        (None, Some(t)) if t.cover_path.is_none() => pattern_src(&track_cover_seed(t), PATTERN_SIDE),
        (None, t) => pattern_src(if t.is_some() { "" } else { "orbis" }, PATTERN_SIDE),
    };
    cache::picture(src, look).size_full().into_any_element()
}

/// Paints a mod's own drawing centred in its box, as large as fits; `place` is the element that shows it.
pub fn render_drawing(place: SharedString, zoom: f32, svg: &SvgMarkup, turn: Turn) -> AnyElement {
    cache::drawing(place, zoom, svg.clone(), turn).size_full().into_any_element()
}

/// `true` once after a drawing was finished: the mods must be painted again.
pub(crate) fn drawings_landed() -> bool {
    cache::landed()
}

/// A mix's square artwork: its own cover when it has one, else its bundled backdrop.
pub fn render_mix_art(mix: &orbis_types::Mix, seed: &str, radius: Pixels) -> AnyElement {
    match crate::genre_art::MIX_ART.get(usize::from(mix.art)).filter(|_| mix.cover_path.is_none()) {
        Some(asset) => rounded_cover(CoverSrc::Asset(asset), Corners::all(radius), false).size_full().into_any_element(),
        None => render_cover_fill(mix.cover_path.as_deref(), seed, radius),
    }
}

/// Full-bleed hero backdrop for a mix: its own cover when it has one, else its bundled backdrop from `art`
/// (`MIX_ART` or `MIX_ART_LIGHT`).
pub fn render_mix_backdrop(mix: &orbis_types::Mix, art: &[&'static str], seed: &str, radius: Pixels) -> AnyElement {
    match art.get(usize::from(mix.art)).filter(|_| mix.cover_path.is_none()) {
        Some(asset) => rounded_cover(CoverSrc::Asset(asset), Corners::all(radius), false).absolute().inset_0().into_any_element(),
        None => render_hero_backdrop(mix.cover_path.as_deref(), seed, radius),
    }
}

/// Album and artist heroes share one height so moving between them doesn't jump.
pub const fn hero_height(stacked: bool) -> f32 {
    if stacked { 420.0 } else { 440.0 }
}

/// Renders a full-bleed hero backdrop using a `vImage`-cached 1024px thumbnail or the generated pattern.
pub fn render_hero_backdrop(cover_path: Option<&FsPath>, seed: &str, radius: Pixels) -> AnyElement {
    let src = match cover_path.and_then(|p| crate::thumb_cache::resolve_thumbnail(p, true)) {
        Some(path) => CoverSrc::File(path),
        None => pattern_src(seed, HERO_PATTERN_SIDE),
    };
    rounded_cover(src, Corners::all(radius), false).absolute().inset_0().into_any_element()
}
