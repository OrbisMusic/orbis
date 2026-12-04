use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{ActionGroup, QueryRequest, StoreWrite, TagPlan};
use std::time::{SystemTime, UNIX_EPOCH};

impl OrbisApp {
    pub(crate) fn load_tag_action_groups_async(&mut self, _cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        self.audio.when(async move { queries.ask(QueryRequest::TagActionGroups).await.flatten() }, |app, res, cx| {
            if let Some(groups) = res {
                app.engine_ui.tag_inspector.tools.groups = groups;
                app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }
        });
    }

    pub fn save_quick_action_group(&mut self, cx: &mut Context<'_, Self>) {
        let actions = self.engine_ui.tag_inspector.tools.collect_selected_actions();
        if actions.is_empty() {
            self.notify_toast(t(self.session.locale, "tags.no_changes"));
            return;
        }
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let id = format!("user.{ts}");
        let n = self.engine_ui.tag_inspector.tools.groups.iter().filter(|g| !g.builtin).count() + 1;
        let group = ActionGroup { id: id.clone(), name: format!("Custom Action #{n}"), actions, builtin: false };
        self.engine_ui.tag_inspector.tools.groups.push(group.clone());
        self.engine_ui.tag_inspector.tools.selected_group_ids.insert(id);
        self.store_write(StoreWrite::SaveTagActionGroup(group));
        self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
    }

    pub fn delete_action_group(&mut self, id: String, cx: &mut Context<'_, Self>) {
        self.engine_ui.tag_inspector.tools.groups.retain(|g| g.id != id || g.builtin);
        self.engine_ui.tag_inspector.tools.selected_group_ids.remove(&id);
        self.store_write(StoreWrite::DeleteTagActionGroup(id));
        self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
    }

    pub fn commit_new_ext_field(&mut self, cx: &mut Context<'_, Self>) {
        let ti = &mut self.engine_ui.tag_inspector;
        let k = ti.ext.new_key.trim().to_uppercase();
        if k.is_empty() || k.contains('=') || !k.is_ascii() {
            ti.error = Some(t(self.session.locale, "tags.ext_invalid_key").into());
        } else {
            let v = std::mem::take(&mut ti.ext.new_val);
            ti.ext.new_key.clear();
            ti.ext.edits.insert(k.clone(), super::FieldBufState::Edited(v));
            ti.focus = Some(super::InspectorFocus::Ext(k));
            ti.error = None;
            ti.preview = None;
        }
        self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
    }

    pub fn handle_tag_inspector_enter(&mut self, cx: &mut Context<'_, Self>) {
        match self.engine_ui.tag_inspector.focus {
            Some(super::InspectorFocus::NewExtKey | super::InspectorFocus::NewExtVal) => self.commit_new_ext_field(cx),
            Some(super::InspectorFocus::OnlineArtist | super::InspectorFocus::OnlineAlbum | super::InspectorFocus::OnlineBarcode) => {
                self.search_online_releases(cx);
            }
            Some(_) => self.preview_tag_inspector(cx),
            None => {}
        }
    }

    pub(super) fn active_tab_plan(&self) -> Option<TagPlan> {
        let ti = &self.engine_ui.tag_inspector;
        match ti.tab {
            super::InspectorTab::Tags => ti.build_form_patch().map(TagPlan::Form),
            super::InspectorTab::Extended => ti.ext.build_plan().map(TagPlan::Extended),
            super::InspectorTab::Artwork => ti.art.staged.clone().map(TagPlan::Cover),
            super::InspectorTab::Tools => ti.tools.build_plan(),
            super::InspectorTab::Online => None,
        }
    }
}
