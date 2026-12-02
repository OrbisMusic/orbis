use super::super::ai_engine::{editable_input, pill_btn};
use super::super::{section_card, setting_row};
use crate::region_views::Dirty;
use crate::settings::ai_state::AiInputField;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder,
};
use orbis_control::backup;
use orbis_types::{BackupLocation, BackupVersionEntry};

pub(super) fn render_backup_card(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let cfg = &app.session.backup;
    let dir_text = backup::resolved_dir(cfg).display().to_string();

    let scope_chip = |id: &'static str, label: &'static str, on: bool, toggle: fn(&mut OrbisApp)| {
        div()
            .id(id)
            .h(p.px(28.0))
            .px(p.px(10.0))
            .rounded(p.r(7.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .bg(if on { p.active_bg } else { p.canvas })
            .border(p.bw())
            .border_color(if on { p.accent } else { p.edge })
            .text_size(p.text(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { p.accent } else { p.subtle })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                toggle(this);
                this.persist();
                this.invalidate_each([Dirty::settings_page()], cx);
            }))
    };

    let scope_row = div()
        .flex()
        .flex_wrap()
        .gap(p.px(6.0))
        .child(scope_chip("bkp-cat", "Catalog DB", cfg.scope.catalog, |a| a.session.backup.scope.catalog = !a.session.backup.scope.catalog))
        .child(scope_chip("bkp-usr", "User Data", cfg.scope.user_data, |a| a.session.backup.scope.user_data = !a.session.backup.scope.user_data))
        .child(scope_chip("bkp-set", "Settings & DAC", cfg.scope.settings, |a| a.session.backup.scope.settings = !a.session.backup.scope.settings))
        .child(scope_chip("bkp-pck", "Themes & Mods", cfg.scope.packs, |a| a.session.backup.scope.packs = !a.session.backup.scope.packs));

    let folder_controls = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(
            div()
                .max_w(p.px(240.0))
                .px(p.px(8.0))
                .py(p.px(5.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .text_size(p.text(11.4))
                .text_color(p.subtle)
                .truncate()
                .child(dir_text),
        )
        .child(pill_btn("bkp-dir", "Choose Folder".into(), false, p, |a, cx| a.choose_backup_dir(cx), cx));

    let ret_next = match cfg.retention {
        5 => 10,
        10 => 20,
        _ => 5,
    };
    let sched_controls = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(pill_btn("bkp-sched", format!("Schedule: {}", cfg.schedule.label()).into(), false, p, |a, cx| a.cycle_backup_schedule(cx), cx))
        .child(pill_btn(
            "bkp-ret",
            format!("Keep: {}", cfg.retention).into(),
            false,
            p,
            move |a, cx| {
                a.session.backup.retention = ret_next;
                a.persist();
                a.invalidate_each([Dirty::settings_page()], cx);
            },
            cx,
        ));

    let active = app.ai_ui.active_field;
    let gdrive_controls = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(b_field("bkp-gd-cid", AiInputField::BackupGdriveClientId, cfg.gdrive_client_id.clone(), "Google OAuth Client ID", false, active, p, cx))
        .when(!app.backup_ui.gdrive_connected, |el| el.child(pill_btn("bkp-gd-conn", "Connect".into(), true, p, |a, cx| a.connect_gdrive_backup(cx), cx)))
        .when(app.backup_ui.gdrive_connected, |el| {
            el.child(pill_btn("bkp-gd-disc", "Disconnect".into(), false, p, |a, cx| a.disconnect_gdrive_backup(cx), cx))
        });

    let s3_controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(6.0))
        .child(b_field("bkp-s3-ep", AiInputField::BackupS3Endpoint, cfg.s3_endpoint.clone(), "Endpoint (blank = AWS)", false, active, p, cx))
        .child(b_field("bkp-s3-rg", AiInputField::BackupS3Region, cfg.s3_region.clone(), "Region", false, active, p, cx))
        .child(b_field("bkp-s3-bk", AiInputField::BackupS3Bucket, cfg.s3_bucket.clone(), "Bucket", false, active, p, cx))
        .child(b_field("bkp-s3-ak", AiInputField::BackupS3AccessKey, cfg.s3_access_key.clone(), "Access Key", false, active, p, cx))
        .child(b_field(
            "bkp-s3-sk",
            AiInputField::BackupS3SecretKey,
            app.backup_ui.s3_secret_draft.clone(),
            if app.backup_ui.s3_has_secret { "Secret saved" } else { "Secret Key" },
            true,
            active,
            p,
            cx,
        ))
        .child(pill_btn("bkp-s3-save", "Save S3".into(), false, p, |a, cx| a.save_s3_backup_config(cx), cx));

    let action_controls = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(pill_btn("bkp-now", if app.backup_ui.busy { "Working..." } else { "Create Backup" }.into(), true, p, |a, cx| a.create_backup_now(cx), cx))
        .child(pill_btn("bkp-ref", "Refresh".into(), false, p, |a, cx| a.refresh_backup_versions(a.backup_ui.include_cloud, cx), cx))
        .child(pill_btn(
            "bkp-cld",
            if app.backup_ui.include_cloud { "Cloud: On" } else { "Cloud: Off" }.into(),
            false,
            p,
            |a, cx| a.refresh_backup_versions(!a.backup_ui.include_cloud, cx),
            cx,
        ));

    let mut rows = vec![
        setting_row("Backup Contents", "Choose which parts to include in backups and restores", scope_row.into_any_element(), false, p),
        setting_row("Local Folder", "Where .orbisbackup archives are stored locally", folder_controls.into_any_element(), false, p),
        setting_row("Auto-Backup & Retention", "Automatic schedule and maximum local versions to keep", sched_controls.into_any_element(), false, p),
        setting_row(
            "Google Drive",
            cfg.gdrive_email.clone().unwrap_or_else(|| "OAuth Desktop PKCE (tokens stored in Keychain)".into()),
            gdrive_controls.into_any_element(),
            false,
            p,
        ),
        setting_row("S3 / R2 / MinIO", "S3-compatible object storage (secret stored in Keychain)", s3_controls.into_any_element(), false, p),
        setting_row(
            "Snapshots",
            format!("{} version(s) found", app.backup_ui.versions.len()),
            action_controls.into_any_element(),
            app.backup_ui.versions.is_empty(),
            p,
        ),
    ];

    let total = app.backup_ui.versions.len();
    for (i, ver) in app.backup_ui.versions.iter().take(12).enumerate() {
        rows.push(render_version_row(i, i + 1 == total.min(12), ver, app.backup_ui.gdrive_connected, app.backup_ui.s3_has_secret, p, cx));
    }

    section_card("Backup & Restore".into(), rows, p)
}

fn b_field(
    id: &'static str,
    f: AiInputField,
    val: String,
    ph: &'static str,
    secret: bool,
    active: Option<AiInputField>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    editable_input(id, f, val, ph.into(), active == Some(f), secret, p, cx)
}

fn render_version_row(idx: usize, last: bool, ver: &BackupVersionEntry, gd: bool, s3: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let kb = (ver.size_bytes / 1024).max(1);
    let size_label = if kb >= 1024 { format!("{:.1} MB", kb as f64 / 1024.0) } else { format!("{kb} KB") };
    let loc_label = match ver.location {
        BackupLocation::Local => "Local",
        BackupLocation::GoogleDrive => "Google Drive",
        BackupLocation::S3 => "S3",
    };
    let meta = format!("{loc_label} · {size_label} · {}", ver.scope.labels().join(", "));
    let v_restore = ver.clone();
    let v_gd = ver.clone();
    let v_s3 = ver.clone();
    let v_del = ver.clone();

    let btns = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .child(pill_btn(
            SharedString::from(format!("bkp-rst-{idx}")),
            "Restore".into(),
            true,
            p,
            move |a, cx| a.restore_backup_version(v_restore.clone(), cx),
            cx,
        ))
        .when(ver.location == BackupLocation::Local && gd, |el| {
            el.child(pill_btn(
                SharedString::from(format!("bkp-upgd-{idx}")),
                "To Drive".into(),
                false,
                p,
                move |a, cx| a.upload_backup_version(v_gd.clone(), BackupLocation::GoogleDrive, cx),
                cx,
            ))
        })
        .when(ver.location == BackupLocation::Local && s3, |el| {
            el.child(pill_btn(
                SharedString::from(format!("bkp-ups3-{idx}")),
                "To S3".into(),
                false,
                p,
                move |a, cx| a.upload_backup_version(v_s3.clone(), BackupLocation::S3, cx),
                cx,
            ))
        })
        .child(pill_btn(SharedString::from(format!("bkp-del-{idx}")), "Delete".into(), false, p, move |a, cx| a.delete_backup_version(v_del.clone(), cx), cx));

    setting_row(ver.file_name.clone(), meta, btns.into_any_element(), last, p)
}
