use super::SavedWindowState;

pub fn enter_mini_window(_w: f32, _h: f32, _sticky: bool) -> Option<SavedWindowState> {
    None
}
pub fn set_window_sticky(_sticky: bool, _saved_behavior: Option<u64>) {}
pub fn exit_mini_window(_saved: Option<SavedWindowState>) {}
pub fn resize_mini_window(_w: f32, _h: f32) {}
pub fn set_traffic_lights_visible(_visible: bool) {}
pub fn resize_main_window(_w: f32, _h: f32) {}
