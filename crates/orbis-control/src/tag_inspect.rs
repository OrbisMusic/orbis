use orbis_db::{OrbisDb, OrbisStore};
use orbis_library::{CoverMeta, FileTagSnapshot, file_writable_reason, read_file_tag_snapshot};
use orbis_types::{
    AggregatedValue, CoverSummary, DEEP_INSPECT_CAP, FileSample, InspectTagsRequest, MAX_SAMPLE_FILES, Reply, TagFieldId, TagInspectionSummary, Track,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::thread;

const INSPECT_WORKERS: usize = 2;
const INSPECT_QUEUE: usize = 16;

pub(crate) fn start_inspect_pool(db: Option<OrbisDb>) -> async_channel::Sender<(InspectTagsRequest, Reply<TagInspectionSummary>)> {
    let (tx, rx) = async_channel::bounded::<(InspectTagsRequest, Reply<TagInspectionSummary>)>(INSPECT_QUEUE);
    for i in 0..INSPECT_WORKERS {
        let rx = rx.clone();
        let db = db.clone();
        if let Err(e) = thread::Builder::new().name(format!("orbis-tag-inspect-{i}")).spawn(move || {
            orbis_analysis::set_utility_qos();
            let store = db.and_then(|d| d.open_store(PathBuf::new()).ok());
            while let Ok((req, reply)) = rx.recv_blocking() {
                if req.cancel.load(Ordering::Acquire) || reply.is_closed() {
                    continue;
                }
                let out = inspect_tags(store.as_ref(), &req);
                if !req.cancel.load(Ordering::Acquire) && !reply.is_closed() {
                    let _ = reply.try_send(out);
                }
            }
        }) {
            eprintln!("orbis: tag inspect worker {i} could not start: {e}");
        }
    }
    tx
}

enum CoverAcc {
    None,
    Same(CoverMeta),
    Mixed,
}

impl CoverAcc {
    fn feed(&mut self, seen_empty: &mut bool, meta: Option<&CoverMeta>) {
        match meta {
            None => {
                *seen_empty = true;
                if matches!(self, Self::Same(_)) {
                    *self = Self::Mixed;
                }
            }
            Some(m) => match self {
                Self::None if *seen_empty => *self = Self::Mixed,
                Self::None => *self = Self::Same(m.clone()),
                Self::Same(prev) if prev == m => {}
                Self::Same(_) | Self::Mixed => *self = Self::Mixed,
            },
        }
    }

    fn into_summary(self) -> CoverSummary {
        match self {
            Self::None => CoverSummary::None,
            Self::Mixed => CoverSummary::Mixed,
            Self::Same(m) => CoverSummary::Same {
                width: m.width,
                height: m.height,
                byte_len: m.byte_len,
                mime: m.mime,
                folder_fallback: false,
            },
        }
    }
}

pub(crate) fn inspect_tags(store: Option<&OrbisStore>, req: &InspectTagsRequest) -> Option<TagInspectionSummary> {
    let store = store?;
    let track_count = store.count_tag_target(&req.target).ok()?;
    let mut fields = if track_count > 0 { store.aggregate_sql_fields(&req.target).ok()? } else { BTreeMap::new() };
    if matches!(fields.get(&TagFieldId::Year), Some(AggregatedValue::Same(v)) if v == "0") {
        fields.insert(TagFieldId::Year, AggregatedValue::Empty);
    }
    let inspect_limit = (track_count as usize).min(DEEP_INSPECT_CAP);
    let ids = if inspect_limit > 0 { store.resolve_tag_target_ids(&req.target, inspect_limit, 0).ok()? } else { Vec::new() };
    let tracks = if ids.is_empty() { Vec::new() } else { store.rows(&ids).ok()? };

    let (mut writable_sample, mut readonly_sample) = (0_u64, 0_u64);
    let mut reasons: BTreeMap<String, u64> = BTreeMap::new();
    let mut file_fields: BTreeMap<TagFieldId, (AggregatedValue, usize)> = BTreeMap::new();
    let (mut cover_acc, mut seen_empty_cover) = (CoverAcc::None, false);
    let mut sample_files = Vec::with_capacity(tracks.len().min(MAX_SAMPLE_FILES));

    for (idx, tr) in tracks.iter().enumerate() {
        if req.cancel.load(Ordering::Acquire) {
            return None;
        }
        match file_writable_reason(&tr.audio_path, &tr.format) {
            Some(reason) => {
                readonly_sample += 1;
                *reasons.entry(reason.to_string()).or_insert(0) += 1;
            }
            None => writable_sample += 1,
        }
        let snap = read_file_tag_snapshot(&tr.audio_path).ok();
        if let Some(ref s) = snap {
            merge_snapshot_fields(&mut file_fields, s);
            cover_acc.feed(&mut seen_empty_cover, s.cover.as_ref());
        } else {
            cover_acc.feed(&mut seen_empty_cover, None);
        }
        if idx < MAX_SAMPLE_FILES {
            sample_files.push(build_file_sample(tr, snap.as_ref()));
        }
    }

    for (fid, (agg, _)) in file_fields {
        if !is_sql_field(fid) || (tracks.len() as u64 == track_count && !matches!(agg, AggregatedValue::Empty)) {
            fields.insert(fid, agg);
        }
    }

    let writable_count = if tracks.is_empty() {
        0
    } else if track_count <= DEEP_INSPECT_CAP as u64 || writable_sample == 0 {
        writable_sample
    } else {
        track_count.saturating_sub(readonly_sample)
    };
    let sampled_files = (track_count > tracks.len() as u64).then_some((tracks.len(), track_count));

    Some(TagInspectionSummary {
        track_count,
        writable_count,
        readonly_reasons: reasons.into_iter().collect(),
        sampled_files,
        fields,
        cover: cover_acc.into_summary(),
        sample_files,
    })
}

fn is_sql_field(f: TagFieldId) -> bool {
    matches!(f, TagFieldId::Title | TagFieldId::Artist | TagFieldId::Album | TagFieldId::Genre | TagFieldId::Label | TagFieldId::Year)
}

fn merge_snapshot_fields(acc: &mut BTreeMap<TagFieldId, (AggregatedValue, usize)>, snap: &FileTagSnapshot) {
    for fid in TagFieldId::ALL {
        let val = snap.fields.get(&fid).map(String::as_str).unwrap_or("");
        let (agg, distinct) = acc.entry(fid).or_insert_with(|| (AggregatedValue::Empty, 0));
        agg.merge(val, distinct);
    }
}

fn build_file_sample(tr: &Track, snap: Option<&FileTagSnapshot>) -> FileSample {
    let mut fields = snap.map(|s| s.fields.clone()).unwrap_or_default();
    fields.entry(TagFieldId::Title).or_insert_with(|| tr.title.clone());
    fields.entry(TagFieldId::Artist).or_insert_with(|| tr.artist.clone());
    fields.entry(TagFieldId::Album).or_insert_with(|| tr.album.clone());
    if !tr.genre.is_empty() {
        fields.entry(TagFieldId::Genre).or_insert_with(|| tr.genre.clone());
    }
    let filename = tr.audio_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent_dir = tr.audio_path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    FileSample { track_id: tr.id.clone(), filename, parent_dir, fields }
}
