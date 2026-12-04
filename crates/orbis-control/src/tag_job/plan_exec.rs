use super::apply::AppliedOutcome;
use orbis_db::OrbisDb;
use orbis_library::{
    apply_actions_to_snapshot, apply_cover_edit_one, apply_extended_plan_one, apply_tag_form_one, compute_autonumber_patch, extract_filename_to_tag,
    read_file_tag_snapshot,
};
use orbis_types::{AutoNumberPlan, TagDiff, TagFieldId, TagFormPatch, TagPlan, TagTarget, Track};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct AutoNumberCtx {
    disc_counts: BTreeMap<u32, u32>,
    next_in_disc: BTreeMap<u32, u32>,
    flat_next: u32,
    total_all: u32,
}

impl AutoNumberCtx {
    pub(super) fn from_tracks(tracks: &[Track], plan: &TagPlan) -> Self {
        let TagPlan::AutoNumber(p) = plan else { return Self::default() };
        let mut ctx = Self { flat_next: p.start_track.max(1), total_all: tracks.len() as u32, ..Default::default() };
        for tr in tracks {
            let disc = track_disc(tr, p);
            *ctx.disc_counts.entry(disc).or_insert(0) += 1;
        }
        ctx
    }

    pub(super) fn from_target(db: &OrbisDb, target: &TagTarget, plan: &TagPlan) -> Self {
        let TagPlan::AutoNumber(p) = plan else { return Self::default() };
        let mut ctx = Self { flat_next: p.start_track.max(1), ..Default::default() };
        if p.write_total {
            let mut after = 0_i64;
            loop {
                let page = db.resolve_tag_target_ids(target, after, 128).unwrap_or_default();
                let Some(&(last, _)) = page.last() else { break };
                after = last;
                let ids: Vec<String> = page.into_iter().map(|(_, id)| id).collect();
                let tracks = db.tracks(&ids).unwrap_or_default();
                ctx.total_all += tracks.len() as u32;
                for tr in &tracks {
                    *ctx.disc_counts.entry(track_disc(tr, p)).or_insert(0) += 1;
                }
            }
        }
        ctx
    }

    fn next_patch(&mut self, tr: &Track, p: &AutoNumberPlan) -> orbis_library::Result<TagFormPatch> {
        let snap = read_file_tag_snapshot(&tr.audio_path)?;
        let disc = p.target_disc.unwrap_or_else(|| snap_disc(&snap).unwrap_or(1));
        let (seq, tot) = if p.reset_per_disc {
            let entry = self.next_in_disc.entry(disc).or_insert_with(|| p.start_track.max(1));
            let s = *entry;
            *entry += 1;
            (s, self.disc_counts.get(&disc).copied())
        } else {
            let s = self.flat_next;
            self.flat_next += 1;
            (s, (self.total_all > 0).then_some(self.total_all))
        };
        Ok(compute_autonumber_patch(&snap, seq, tot, p))
    }
}

fn track_disc(tr: &Track, p: &AutoNumberPlan) -> u32 {
    if let Some(d) = p.target_disc {
        return d;
    }
    read_file_tag_snapshot(&tr.audio_path).ok().and_then(|s| snap_disc(&s)).unwrap_or(1)
}

fn snap_disc(snap: &orbis_library::FileTagSnapshot) -> Option<u32> {
    snap.fields.get(&TagFieldId::DiscNumber).and_then(|s| s.split('/').next()?.trim().parse::<u32>().ok()).filter(|&n| n > 0)
}

pub(super) fn preview_plan_one(tr: &Track, plan: &TagPlan, auto: &mut AutoNumberCtx) -> orbis_library::Result<Vec<TagDiff>> {
    match plan {
        TagPlan::Form(form) => Ok(apply_tag_form_one(tr, form, true)?.diffs),
        TagPlan::Extended(ext) => Ok(apply_extended_plan_one(tr, ext, true)?.diffs),
        TagPlan::Cover(cov) => Ok(apply_cover_edit_one(tr, cov, true)?.diffs),
        TagPlan::FilenameToTag(f) => Ok(apply_tag_form_one(tr, &extract_filename_to_tag(&tr.audio_path, &f.pattern)?, true)?.diffs),
        TagPlan::AutoNumber(p) => Ok(apply_tag_form_one(tr, &auto.next_patch(tr, p)?, true)?.diffs),
        TagPlan::Actions(acts) => {
            let patch = apply_actions_to_snapshot(&read_file_tag_snapshot(&tr.audio_path)?, tr, acts);
            Ok(apply_tag_form_one(tr, &patch, true)?.diffs)
        }
    }
}

pub(super) fn execute_plan_one(tr: &Track, plan: &TagPlan, auto: &mut AutoNumberCtx) -> orbis_library::Result<AppliedOutcome> {
    match plan {
        TagPlan::Form(form) => wrap_form(tr, form),
        TagPlan::Extended(ext) => {
            let out = apply_extended_plan_one(tr, ext, false)?;
            Ok(AppliedOutcome { has_diffs: !out.diffs.is_empty(), undo_fields: Vec::new(), undo_extended: out.undo_extended, cover_touched: false, post_stamp: out.post_stamp })
        }
        TagPlan::Cover(cov) => {
            let out = apply_cover_edit_one(tr, cov, false)?;
            Ok(AppliedOutcome { has_diffs: !out.diffs.is_empty(), undo_fields: Vec::new(), undo_extended: Vec::new(), cover_touched: !out.diffs.is_empty(), post_stamp: out.post_stamp })
        }
        TagPlan::FilenameToTag(f) => wrap_form(tr, &extract_filename_to_tag(&tr.audio_path, &f.pattern)?),
        TagPlan::AutoNumber(p) => wrap_form(tr, &auto.next_patch(tr, p)?),
        TagPlan::Actions(acts) => {
            let patch = apply_actions_to_snapshot(&read_file_tag_snapshot(&tr.audio_path)?, tr, acts);
            wrap_form(tr, &patch)
        }
    }
}

fn wrap_form(tr: &Track, form: &TagFormPatch) -> orbis_library::Result<AppliedOutcome> {
    let out = apply_tag_form_one(tr, form, false)?;
    Ok(AppliedOutcome {
        has_diffs: !out.diffs.is_empty(),
        undo_fields: out.undo_fields.into_iter().map(|u| (u.field, u.before)).collect(),
        undo_extended: Vec::new(),
        cover_touched: false,
        post_stamp: out.post_stamp,
    })
}
