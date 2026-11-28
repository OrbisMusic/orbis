//! Edit Widgets mode (grid overlay, gallery, drag and snap).

use crate::state::OrbisApp;

pub struct EditState;

impl OrbisApp {
    pub fn enter_widget_edit(&mut self) {
        self.desktop_widgets.edit = Some(EditState);
    }
}
