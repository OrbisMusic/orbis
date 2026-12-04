use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{ActionGroup, OrbisCommand, QueryRequest, StoreWrite, TagPlan};
use std::time::{SystemTime, UNIX_EPOCH};

impl OrbisApp {
    pub(crate) fn load_tag_action_groups_async(&mut self, _cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        self.audio.when(async move { queries.ask(QueryRequest::TagActionGroups).await }, |app, res, cx| {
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
        self.store_write(StoreWrite::SaveTagActionGroup(group), |_, _| {});
        self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
    }

    pub fn delete_action_group(&mut self, id: String, cx: &mut Context<'_, Self>) {
        self.engine_ui.tag_inspector.tools.groups.retain(|g| g.id != id || g.builtin);
        self.engine_ui.tag_inspector.tools.selected_group_ids.remove(&id);
        self.store_write(StoreWrite::DeleteTagActionGroup(id), |_, _| {});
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

    pub fn preview_tag_inspector(&mut self, _cx: &mut Context<'_, Self>) {
        let Some(target) = self.engine_ui.tag_inspector.target.clone() else { return };
        let Some(plan) = self.active_tab_plan() else {
            self.engine_ui.tag_inspector.preview = None;
            self.notify_toast(t(self.session.locale, "tags.no_changes"));
            return;
        };
        self.engine_ui.tag_inspector.preview_busy = true;
        self.send_tag_cmd(OrbisCommand::PreviewTagPlan { target, plan });
    }

    pub fn apply_tag_inspector(&mut self, _cx: &mut Context<'_, Self>) {
        let Some(target) = self.engine_ui.tag_inspector.target.clone() else { return };
        let Some(plan) = self.active_tab_plan() else {
            self.notify_toast(t(self.session.locale, "tags.no_changes"));
            return;
        };
        let scope = match &plan {
            TagPlan::Form(_) | TagPlan::FilenameToTag(_) | TagPlan::AutoNumber(_) | TagPlan::Actions(_) => super::state::ActiveJobScope::CoreFields,
            TagPlan::Extended(_) => super::state::ActiveJobScope::ExtendedFields,
            TagPlan::Cover(_) => super::state::ActiveJobScope::CoverOnly,
            TagPlan::FormAndCover { .. } => super::state::ActiveJobScope::CoreAndCover,
        };
        self.engine_ui.tag_inspector.active_job_scope = Some(scope);
        let label = format!("Edit {}", self.engine_ui.tag_inspector.target_label);
        self.send_tag_cmd(OrbisCommand::StartTagJob { target, plan, label });
    }

    pub fn undo_tag_inspector(&mut self, _cx: &mut Context<'_, Self>) {
        let Some(u) = &self.engine_ui.tag_inspector.latest_undo else { return };
        self.engine_ui.tag_inspector.active_job_scope = None;
        self.send_tag_cmd(OrbisCommand::UndoTagTransaction { tx_id: u.tx_id.clone() });
    }

    pub fn cancel_tag_inspector_job(&mut self) {
        if let Some((job_id, ..)) = self.engine_ui.tag_inspector.active_job {
            let cmd = OrbisCommand::CancelTagJob { job_id };
            if self.remote_bridge.is_remote_client() {
                self.remote_bridge.send_async(cmd);
            } else {
                self.audio.dispatch(cmd);
            }
        }
    }

    pub(super) fn active_tab_plan(&self) -> Option<TagPlan> {
        let ti = &self.engine_ui.tag_inspector;
        match ti.tab {
            super::InspectorTab::Tags => match (ti.build_form_patch(), ti.art.staged.clone()) {
                (Some(form), Some(cover)) => Some(TagPlan::FormAndCover { form, cover }),
                (Some(form), None) => Some(TagPlan::Form(form)),
                (None, Some(cover)) => Some(TagPlan::Cover(cover)),
                (None, None) => None,
            },
            super::InspectorTab::Extended => ti.ext.build_plan().map(TagPlan::Extended),
            super::InspectorTab::Artwork => ti.art.staged.clone().map(TagPlan::Cover),
            super::InspectorTab::Tools => ti.tools.build_plan(),
            super::InspectorTab::Online => None,
        }
    }
}
