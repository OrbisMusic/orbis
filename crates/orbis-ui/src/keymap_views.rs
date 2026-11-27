use crate::keymap::apply_text_key;
use crate::radio::RadioAddField;
use crate::state::{ActiveNav, OrbisApp};
use gpui::{Context, KeyDownEvent};

impl OrbisApp {
    pub(crate) fn handle_extra_view_escape(&mut self) -> bool {
        match self.nav {
            ActiveNav::Search if self.search_view.preview.active_id().is_some() => {
                self.stop_online_preview();
                true
            }
            ActiveNav::Search if !self.search_view.query.is_empty() => {
                self.search_view.clear_query();
                true
            }
            ActiveNav::LiveRadio if self.radio_view.adding => {
                self.radio_view.close_add_form();
                true
            }
            ActiveNav::LiveRadio if self.radio_view.filter_active => {
                self.radio_view.clear_filter();
                true
            }
            ActiveNav::Composers if self.composers_view.filter_active => {
                self.composers_view.clear_filter();
                true
            }
            ActiveNav::Composers if self.composers_view.selected.is_some() => {
                self.composers_view.selected = None;
                true
            }
            ActiveNav::Compositions if self.compositions_view.filter_active => {
                self.compositions_view.clear_filter();
                true
            }
            ActiveNav::Tags if self.user_tags_view.creating => {
                self.user_tags_view.close_creator();
                true
            }
            ActiveNav::Tags if self.user_tags_view.adding_tracks => {
                self.user_tags_view.adding_tracks = false;
                self.user_tags_view.picker_query.clear();
                true
            }
            ActiveNav::Tags if self.user_tags_view.filter_active => {
                self.user_tags_view.clear_filter();
                true
            }
            ActiveNav::Tags if self.user_tags_view.selected_tag_id.is_some() => {
                self.user_tags_view.selected_tag_id = None;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn handle_extra_view_text_field(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if self.nav == ActiveNav::Search && self.search_view.input_focused {
            if mods.platform && key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    crate::search::ime::apply_ime_replace(
                        &mut self.search_view.query,
                        &mut self.search_view.marked_range,
                        None,
                        text.trim(),
                    );
                    self.on_search_query_changed(true, cx);
                    cx.notify();
                }
                cx.stop_propagation();
                return true;
            }
            if mods.platform && key == "backspace" {
                self.search_view.clear_query();
                cx.notify();
                cx.stop_propagation();
                return true;
            }
            if key == "backspace" {
                if self.search_view.marked_range.is_none() {
                    self.search_view.query.pop();
                    self.on_search_query_changed(false, cx);
                    cx.notify();
                }
                cx.stop_propagation();
                return true;
            }
            if key == "enter" {
                self.search_view.marked_range = None;
                self.on_search_query_changed(true, cx);
                cx.notify();
                cx.stop_propagation();
                return true;
            }
            if matches!(key, "left" | "right" | "up" | "down" | "tab" | "delete")
                && self.search_view.marked_range.is_none()
            {
                cx.stop_propagation();
                return true;
            }
            if !mods.platform && !mods.control {
                // Propagate to macOS NSTextInputContext -> EntityInputHandler for native Vietnamese/IME typing,
                // while returning true to prevent global Space/M/Arrow playback shortcuts from firing.
                return true;
            }
            return false;
        }

        if self.nav == ActiveNav::LiveRadio {
            if let Some(field) = self.radio_view.active_field {
                if mods.platform && key.eq_ignore_ascii_case("v") {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(text) = item.text()
                    {
                        let cleaned = text.replace(['\r', '\n'], "");
                        self.radio_view.field_mut(field).push_str(cleaned.trim());
                        cx.notify();
                    }
                    return true;
                }
                if key == "tab" {
                    self.radio_view.active_field = Some(match field {
                        RadioAddField::Name => RadioAddField::Url,
                        RadioAddField::Url => RadioAddField::Genre,
                        RadioAddField::Genre => RadioAddField::Name,
                    });
                    cx.notify();
                    return true;
                }
                if key == "enter" {
                    self.submit_custom_radio_station();
                    cx.notify();
                } else if apply_text_key(self.radio_view.field_mut(field), ev) {
                    cx.notify();
                }
                return true;
            }
            if self.radio_view.filter_active {
                if key == "enter" { self.radio_view.filter_active = false; cx.notify(); }
                else if apply_text_key(&mut self.radio_view.filter, ev) { cx.notify(); }
                return true;
            }
        }
        if self.nav == ActiveNav::Composers && self.composers_view.filter_active {
            if key == "enter" { self.composers_view.filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.composers_view.filter, ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::Compositions && self.compositions_view.filter_active {
            if key == "enter" { self.compositions_view.filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.compositions_view.filter, ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::Tags {
            if self.user_tags_view.creating {
                if key == "enter" { self.create_user_tag_from_draft(); cx.notify(); }
                else if apply_text_key(&mut self.user_tags_view.draft_name, ev) { cx.notify(); }
                return true;
            }
            if self.user_tags_view.adding_tracks {
                if key == "enter" { self.user_tags_view.adding_tracks = false; self.user_tags_view.picker_query.clear(); cx.notify(); }
                else if apply_text_key(&mut self.user_tags_view.picker_query, ev) { cx.notify(); }
                return true;
            }
            if self.user_tags_view.filter_active {
                if key == "enter" { self.user_tags_view.filter_active = false; cx.notify(); }
                else if apply_text_key(&mut self.user_tags_view.filter, ev) { cx.notify(); }
                return true;
            }
        }
        false
    }
}
