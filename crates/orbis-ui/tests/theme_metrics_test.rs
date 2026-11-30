use gpui::px;
use orbis_deck::{ResolvedTheme, SemanticColors, ThemeChrome, ThemeTypography};
use orbis_ui::responsive::LayoutMetrics;
use orbis_ui::theme::{Palette, parse_hex_rgba};
use orbis_ui::theme_metrics::ThemeMetrics;
use orbis_ui::tracks::state::TrackColumnVisibility;

fn resolved_with(
    colors: SemanticColors,
    base_size: f32,
    corner_radius: f32,
    border_width: f32,
    ui_font: Option<&str>,
    mono_font: Option<&str>,
) -> ResolvedTheme {
    ResolvedTheme {
        id: "test-theme".into(),
        name: "Test Theme".into(),
        colors,
        typography: ThemeTypography {
            ui_font: ui_font.map(str::to_string),
            mono_font: mono_font.map(str::to_string),
            base_size,
        },
        chrome: ThemeChrome {
            corner_radius,
            border_width,
            ..ThemeChrome::default()
        },
        takeover: false,
        mini_player: None,
        widgets_skin: None,
    }
}

#[test]
fn parse_hex_rgba_supports_short_six_and_eight_digit_hex() {
    let short = parse_hex_rgba("#f0a").expect("#rgb parses");
    assert!(
        (short.r - 1.0).abs() < 1e-4
            && short.g < 1e-4
            && (short.b - 170.0 / 255.0).abs() < 1e-4
            && (short.a - 1.0).abs() < 1e-4
    );

    let six = parse_hex_rgba("#112233").expect("#rrggbb parses");
    assert!(
        (six.r - 17.0 / 255.0).abs() < 1e-4
            && (six.g - 34.0 / 255.0).abs() < 1e-4
            && (six.b - 51.0 / 255.0).abs() < 1e-4
    );

    let eight = parse_hex_rgba("#10203080").expect("#rrggbbaa parses");
    assert!((eight.a - 128.0 / 255.0).abs() < 1e-4);

    assert!(parse_hex_rgba("not-a-color").is_none());
    assert!(parse_hex_rgba("#+12345").is_none());
}

#[test]
fn palette_from_resolved_applies_custom_dark_and_light_tokens() {
    let mut dark_colors = SemanticColors::default_dark();
    dark_colors.canvas = "#050608".into();
    dark_colors.surface = "#111218".into();
    dark_colors.raised = "#181920".into();
    dark_colors.hover = "#20222c".into();
    dark_colors.dim = "#555866".into();
    dark_colors.accent = "#ff8800".into();
    dark_colors.accent_ink = "#110800".into();
    dark_colors.danger = "#e11d48".into();
    dark_colors.warning = "#f59e0b".into();
    dark_colors.success = "#10b981".into();

    let dark_theme = resolved_with(
        dark_colors,
        14.0,
        10.0,
        1.5,
        Some("Inter"),
        Some("JetBrains Mono"),
    );
    let dark_pal = Palette::from_resolved(&dark_theme);
    assert!((dark_pal.canvas.r - 5.0 / 255.0).abs() < 1e-4);
    assert!(
        (dark_pal.accent.r - 1.0).abs() < 1e-4 && (dark_pal.accent.g - 136.0 / 255.0).abs() < 1e-4
    );
    assert!((dark_pal.surface.b - 24.0 / 255.0).abs() < 1e-4);
    assert!((dark_pal.danger.r - 225.0 / 255.0).abs() < 1e-4);
    assert!((dark_pal.success.g - 185.0 / 255.0).abs() < 1e-4);

    // Light custom palette MUST NOT be skipped!
    let mut light_colors = SemanticColors::default_light();
    light_colors.canvas = "#c0c0c0".into();
    light_colors.card = "#dfdfdf".into();
    light_colors.accent = "#000080".into();
    light_colors.ink = "#000000".into();

    let light_theme = resolved_with(light_colors, 12.0, 0.0, 2.0, None, None);
    let light_pal = Palette::from_resolved(&light_theme);
    assert!((light_pal.canvas.r - 192.0 / 255.0).abs() < 1e-4);
    assert!((light_pal.accent.b - 128.0 / 255.0).abs() < 1e-4 && light_pal.accent.r < 1e-4);
    assert_eq!(light_pal.r(12.0), px(0.0));
}

#[test]
fn theme_metrics_scales_text_px_radius_and_border_correctly() {
    let theme = resolved_with(
        SemanticColors::default_dark(),
        13.5,
        12.0,
        1.0,
        Some("Inter"),
        Some("JetBrains Mono"),
    );
    let m1 = ThemeMetrics::from_resolved(&theme, 1.5);
    assert_eq!(m1.ui_font.as_ref(), "Inter");
    assert_eq!(m1.mono_font.as_ref(), "JetBrains Mono");
    assert_eq!(m1.px(20.0), px(30.0));
    assert_eq!(m1.text(14.0), px(21.0));
    assert_eq!(m1.r(12.0), px(18.0));
    assert_eq!(m1.r(999.0), px(999.0));
    assert_eq!(m1.bw(), px(1.5));

    let large_font = resolved_with(SemanticColors::default_dark(), 18.0, 6.0, 0.5, None, None);
    let m2 = ThemeMetrics::from_resolved(&large_font, 1.0);
    assert_eq!(m2.text(13.5), px(18.0));
    assert_eq!(m2.r(12.0), px(6.0));
    assert_eq!(m2.bw(), px(1.0));

    let win98 = resolved_with(SemanticColors::default_light(), 13.5, 0.0, 0.0, None, None);
    let m3 = ThemeMetrics::from_resolved(&win98, 1.25);
    assert_eq!(m3.r(12.0), px(0.0));
    assert_eq!(m3.r(999.0), px(0.0));
    assert_eq!(m3.bw(), px(0.0));

    let pal = Palette::from_resolved(&theme).with_metrics(&m1);
    assert_eq!(pal.text(14.0), px(21.0));
    assert_eq!(pal.px(10.0), px(15.0));
    assert_eq!(pal.r(12.0), px(18.0));
    assert_eq!(pal.bw(), px(1.5));
}

#[test]
fn layout_metrics_compute_zoomed_matches_logical_viewport() {
    let zoomed = LayoutMetrics::compute_zoomed(1360.0, 860.0, 1.5, true, 232.0, false);
    let expected = LayoutMetrics::compute(1360.0 / 1.5, 860.0 / 1.5, true, 232.0, false);
    assert_eq!(zoomed, expected);

    let all_cols = TrackColumnVisibility {
        index: true,
        length: true,
        artist: true,
        album: true,
        format: true,
        genre: true,
        rating: true,
        plays: true,
    };
    assert_eq!(zoomed.album_cols(), expected.album_cols());
    assert_eq!(zoomed.shelf_cols(), expected.shelf_cols());
    assert_eq!(zoomed.genre_cols(), expected.genre_cols());
    assert_eq!(
        zoomed.tracks_visible_cols(all_cols),
        expected.tracks_visible_cols(all_cols)
    );
    assert_eq!(zoomed.player_compact(), expected.player_compact());
    assert_eq!(zoomed.settings_stacked(), expected.settings_stacked());

    let clamped_hi = LayoutMetrics::compute_zoomed(1360.0, 860.0, 9.0, true, 232.0, false);
    assert_eq!(
        clamped_hi,
        LayoutMetrics::compute(1360.0 / 2.5, 860.0 / 2.5, true, 232.0, false)
    );
}
