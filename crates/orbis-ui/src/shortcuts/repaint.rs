use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use gpui::Context;

impl OrbisApp {
    /// Redraws what the catalog command `id` changed; commands that reach into several areas still redraw everything.
    pub(super) fn repaint_after_shortcut(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        match id {
            // The like repaints itself.
            "playback.like" => {}
            // Opening a page or the visualizer: the page under it, the sidebar, the titlebar, player buttons and menus.
            "app.visualizer" => self.invalidate(Dirty::Nav, cx),
            _ if id.starts_with("nav.") => self.invalidate(Dirty::Nav, cx),
            "playback.volume_up" | "playback.volume_down" | "playback.mute" => self.invalidate_each([Dirty::Volume, Dirty::Toast], cx),
            "playback.shuffle" | "playback.repeat" => self.invalidate_each([Dirty::Transport, Dirty::Toast], cx),
            "app.bookmark" => self.invalidate_each([Dirty::Layer(LayerKind::Titlebar), Dirty::Toast], cx),
            // The palette also closes the avatar menu and the output picker.
            "app.command_palette" | "app.signal_path" | "app.new_playlist" | "app.lens" | "app.shortcuts" => {
                self.invalidate_each(Dirty::modal(), cx);
                self.invalidate_each([Dirty::Layer(LayerKind::Menus), Dirty::Toast], cx);
            }
            "app.mini_player" | "app.appearance" | "app.next_layout" | "app.widgets" => self.invalidate(Dirty::All, cx),
            _ => self.invalidate(Dirty::All, cx),
        }
    }
}
