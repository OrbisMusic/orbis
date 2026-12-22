use crate::state::{SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use crate::tracks::state::TrackColumnVisibility;

pub const SIDEBAR_COLLAPSE_W: f32 = 820.0;
pub const FULL_WIN_MIN_W: f32 = 760.0;
pub const FULL_WIN_MIN_H: f32 = 520.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutMetrics {
    pub win_w: f32,
    pub win_h: f32,
    pub want_sidebar: bool,
    pub drawer_open: bool,
    pub sidebar_w: f32,
    pub main_pad_x: f32,
    pub content_w: f32,
    pub player_h: f32,
}

impl Default for LayoutMetrics {
    fn default() -> Self {
        Self::compute(1360.0, 860.0, true, SIDEBAR_MIN_WIDTH, false)
    }
}

impl LayoutMetrics {
    pub fn compute(win_w: f32, win_h: f32, want_sidebar: bool, raw_sidebar_w: f32, drawer_open: bool) -> Self {
        let win_w = win_w.max(320.0);
        let win_h = win_h.max(240.0);
        let compact_win = win_w < SIDEBAR_COLLAPSE_W;
        let max_side = (win_w * 0.34).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
        let sidebar_w = if compact_win { SIDEBAR_MIN_WIDTH.min((win_w - 48.0).max(200.0)) } else { raw_sidebar_w.clamp(SIDEBAR_MIN_WIDTH, max_side) };
        let pinned = want_sidebar && !compact_win;
        let main_pad_x = if win_w >= 1120.0 {
            36.0
        } else if win_w >= 860.0 {
            24.0
        } else {
            16.0
        };
        let taken_side = if pinned { sidebar_w } else { 0.0 };
        let content_w = (win_w - taken_side - main_pad_x * 2.0).max(240.0);
        let player_h = if win_w < 900.0 { 92.0 } else { 78.0 };

        Self { win_w, win_h, want_sidebar, drawer_open: want_sidebar && compact_win && drawer_open, sidebar_w, main_pad_x, content_w, player_h }
    }

    pub fn compute_zoomed(win_w: f32, win_h: f32, zoom: f32, want_sidebar: bool, raw_sidebar_w: f32, drawer_open: bool) -> Self {
        let zoom = if zoom.is_finite() { zoom.clamp(0.5, 2.5) } else { 1.0 };
        Self::compute(win_w / zoom, win_h / zoom, want_sidebar, raw_sidebar_w, drawer_open)
    }

    /// Width of the main area edge to edge, page padding included.
    pub fn bleed_w(&self) -> f32 {
        self.content_w + self.main_pad_x * 2.0
    }

    pub fn is_compact_window(&self) -> bool {
        self.win_w < SIDEBAR_COLLAPSE_W
    }
    pub fn sidebar_pinned(&self) -> bool {
        self.want_sidebar && !self.is_compact_window()
    }
    pub fn sidebar_overlay(&self) -> bool {
        self.drawer_open
    }
    pub fn sidebar_shown(&self) -> bool {
        self.sidebar_pinned() || self.sidebar_overlay()
    }

    pub fn player_compact(&self) -> bool {
        self.win_w < 900.0
    }
    pub fn player_hide_badge_text(&self) -> bool {
        self.win_w < 780.0
    }

    pub fn shelf_cols(&self) -> usize {
        let gap = if self.content_w < 640.0 { 12.0 } else { 18.0 };
        ((self.content_w + gap) / (204.0 + gap)).ceil().max(2.0) as usize
    }

    pub fn album_cols(&self) -> usize {
        if self.content_w >= 1220.0 {
            6
        } else if self.content_w >= 960.0 {
            5
        } else if self.content_w >= 720.0 {
            4
        } else if self.content_w >= 480.0 {
            3
        } else {
            2
        }
    }

    pub fn album_card_h(&self, cols: usize, gap: f32) -> f32 {
        let c = cols.max(1) as f32;
        ((self.content_w - gap * (c - 1.0)) / c).clamp(124.0, 204.0)
    }

    pub fn artist_cols(&self) -> usize {
        if self.content_w >= 960.0 {
            5
        } else if self.content_w >= 720.0 {
            4
        } else if self.content_w >= 480.0 {
            3
        } else {
            2
        }
    }

    pub fn artist_avatar_sz(&self, cols: usize, gap: f32) -> f32 {
        let c = cols.max(1) as f32;
        ((self.content_w - gap * (c - 1.0)) / c).clamp(108.0, 168.0)
    }

    pub fn genre_cols(&self) -> usize {
        if self.content_w >= 760.0 {
            3
        } else if self.content_w >= 460.0 {
            2
        } else {
            1
        }
    }

    pub fn settings_stacked(&self) -> bool {
        self.content_w < 700.0
    }
    pub fn album_detail_stacked(&self) -> bool {
        self.content_w < 640.0
    }
    pub fn show_track_row_album(&self) -> bool {
        self.content_w >= 580.0
    }

    pub fn modal_size(&self) -> (f32, f32) {
        self.modal_size_for(false)
    }

    pub fn modal_size_for(&self, wide: bool) -> (f32, f32) {
        if wide {
            ((self.win_w - 48.0).clamp(300.0, 760.0), (self.win_h - 56.0).clamp(280.0, 780.0))
        } else {
            ((self.win_w - 32.0).clamp(300.0, 560.0), (self.win_h - 48.0).clamp(280.0, 680.0))
        }
    }

    pub fn tracks_visible_cols(&self, user: TrackColumnVisibility) -> TrackColumnVisibility {
        let w = self.content_w;
        TrackColumnVisibility {
            index: user.index && w >= 460.0,
            length: user.length && w >= 520.0,
            artist: user.artist,
            album: user.album && w >= 660.0,
            format: user.format && w >= 800.0,
            genre: user.genre && w >= 940.0,
            rating: user.rating && w >= 720.0,
            plays: user.plays && w >= 760.0,
        }
    }

    pub fn tracks_flex_mins(&self) -> (f32, f32, f32) {
        if self.content_w >= 860.0 {
            (180.0, 120.0, 120.0)
        } else if self.content_w >= 620.0 {
            (150.0, 100.0, 100.0)
        } else {
            (120.0, 84.0, 84.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoints_adapt_sidebar_grids_and_columns_without_overflow() {
        let wide = LayoutMetrics::compute(1360.0, 860.0, true, 232.0, false);
        assert!(wide.sidebar_pinned());
        assert_eq!(wide.shelf_cols(), 5);
        assert_eq!(wide.album_cols(), 5);
        assert_eq!(wide.artist_cols(), 5);
        assert_eq!(wide.genre_cols(), 3);
        assert!(!wide.player_compact());
        assert!(!wide.settings_stacked());

        let ultrawide = LayoutMetrics::compute(1920.0, 1080.0, true, 232.0, false);
        assert!(ultrawide.shelf_cols() > wide.shelf_cols());

        let narrow = LayoutMetrics::compute(760.0, 520.0, true, 232.0, false);
        assert!(!narrow.sidebar_pinned());
        assert!(narrow.is_compact_window());
        assert!(narrow.player_compact());
        assert_eq!(narrow.album_cols(), 4);
        assert_eq!(narrow.genre_cols(), 2);

        let all_cols = TrackColumnVisibility { index: true, length: true, artist: true, album: true, format: true, genre: true, rating: true, plays: true };
        let eff = narrow.tracks_visible_cols(all_cols);
        assert!(!eff.genre && !eff.format && !eff.plays && eff.album && eff.artist);

        let tiny = LayoutMetrics::compute(500.0, 480.0, true, 300.0, true);
        assert!(tiny.sidebar_overlay());
        assert!(tiny.settings_stacked());
        assert!(tiny.album_detail_stacked());
        let (mw, mh) = tiny.modal_size();
        assert!(mw <= tiny.win_w - 32.0 && mh <= tiny.win_h - 48.0);
    }
}
