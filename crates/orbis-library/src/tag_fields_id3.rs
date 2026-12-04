use lofty::TextEncoding;
use lofty::id3::v2::{CommentFrame, Frame, FrameId, Id3v2Tag, TextInformationFrame, UnsynchronizedTextFrame};
use lofty::tag::Accessor;
use orbis_types::{FieldEdit, TagFieldId};
use std::borrow::Cow;

fn parse_u32(v: &str) -> Option<u32> {
    v.trim().parse::<u32>().ok()
}

fn pair_part(raw: Option<&str>, second: bool) -> Option<String> {
    let s = raw?.trim();
    let mut parts = s.split(['/', '\0']);
    let picked = if second { parts.nth(1) } else { parts.next() }?;
    let trimmed = picked.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn get_user_text_ci<'a>(tag: &'a Id3v2Tag, key: &str) -> Option<&'a str> {
    tag.into_iter().find_map(|f| match f {
        Frame::UserText(u) if u.description.eq_ignore_ascii_case(key) => Some(u.content.as_str()),
        _ => None,
    })
}

pub(crate) fn set_user_text_ci(tag: &mut Id3v2Tag, key: &str, val: Option<String>) {
    let existing: Vec<String> = (&*tag)
        .into_iter()
        .filter_map(|f| match f {
            Frame::UserText(u) if u.description.eq_ignore_ascii_case(key) => Some(u.description.clone()),
            _ => None,
        })
        .collect();
    for desc in existing {
        let _ = tag.remove_user_text(&desc);
    }
    if let Some(v) = val {
        let _ = tag.insert_user_text(key.to_string(), v);
    }
}

fn timestamp_or_text(tag: &Id3v2Tag, id: &'static str) -> Option<String> {
    match tag.get(&FrameId::Valid(Cow::Borrowed(id)))? {
        Frame::Timestamp(ts) => Some(ts.timestamp.to_string()),
        Frame::Text(t) => Some(t.value.clone()),
        _ => None,
    }
}

pub(crate) fn read_id3_field(tag: &Id3v2Tag, f: TagFieldId) -> Option<String> {
    let frame = |id: &'static str| tag.get_text(&FrameId::Valid(Cow::Borrowed(id))).map(str::to_string);
    let txxx = |k: &str| get_user_text_ci(tag, k).map(str::to_string);
    let raw = match f {
        TagFieldId::Title => tag.title().map(Cow::into_owned),
        TagFieldId::Artist => tag.artist().map(Cow::into_owned),
        TagFieldId::AlbumArtist => frame("TPE2"),
        TagFieldId::Album => tag.album().map(Cow::into_owned),
        TagFieldId::Genre => tag.genres().map(|g| g.collect::<Vec<_>>().join("; ")).or_else(|| tag.genre().map(Cow::into_owned)),
        TagFieldId::Year => timestamp_or_text(tag, "TDRC")
            .or_else(|| timestamp_or_text(tag, "TYER"))
            .or_else(|| timestamp_or_text(tag, "TDOR"))
            .or_else(|| tag.year().map(|y| y.to_string())),
        TagFieldId::TrackNumber => tag.track().map(|n| n.to_string()),
        TagFieldId::TrackTotal => tag.track_total().map(|n| n.to_string()),
        TagFieldId::DiscNumber => tag.disk().map(|n| n.to_string()),
        TagFieldId::DiscTotal => tag.disk_total().map(|n| n.to_string()),
        TagFieldId::Comment => tag.comments().next().map(|c| c.content.clone()).or_else(|| tag.comment().map(Cow::into_owned)),
        TagFieldId::Lyrics => tag.unsync_text().next().map(|u| u.content.clone()),
        TagFieldId::Composer => frame("TCOM"),
        TagFieldId::Conductor => frame("TPE3"),
        TagFieldId::Work => frame("TIT1").or_else(|| frame("GRP1")).or_else(|| txxx("WORK")),
        TagFieldId::Movement => frame("MVNM"),
        TagFieldId::MovementNumber => pair_part(tag.get_text(&FrameId::Valid(Cow::Borrowed("MVIN"))), false),
        TagFieldId::Label => frame("TPUB"),
        TagFieldId::CatalogNumber => txxx("CATALOGNUMBER"),
        TagFieldId::Producer => txxx("PRODUCER"),
        TagFieldId::Engineer => txxx("ENGINEER"),
        TagFieldId::Mastering => txxx("MASTERING").or_else(|| txxx("MASTERING ENGINEER")),
        TagFieldId::Soloist => txxx("SOLOIST"),
        TagFieldId::Orchestra => txxx("ORCHESTRA").or_else(|| txxx("ENSEMBLE")),
        TagFieldId::Isrc => frame("TSRC"),
        TagFieldId::Barcode => txxx("BARCODE"),
    };
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn apply_id3_field(tag: &mut Id3v2Tag, f: TagFieldId, edit: &FieldEdit<String>) -> bool {
    let FieldEdit::Set(v) = edit else {
        return matches!(edit, FieldEdit::Clear) && clear_id3_field(tag, f);
    };
    let set_frame = |tag: &mut Id3v2Tag, id: &'static str, v: String| {
        tag.insert(Frame::Text(TextInformationFrame::new(FrameId::Valid(Cow::Borrowed(id)), TextEncoding::UTF8, v)));
    };
    match f {
        TagFieldId::Title => tag.set_title(v.clone()),
        TagFieldId::Artist => tag.set_artist(v.clone()),
        TagFieldId::AlbumArtist => set_frame(tag, "TPE2", v.clone()),
        TagFieldId::Album => tag.set_album(v.clone()),
        TagFieldId::Genre => tag.set_genre(v.clone()),
        TagFieldId::Year => {
            let _ = tag.remove(&FrameId::Valid(Cow::Borrowed("TYER")));
            set_frame(tag, "TDRC", v.clone());
        }
        TagFieldId::TrackNumber => {
            let Some(n) = parse_u32(v) else { return false };
            tag.set_track(n);
        }
        TagFieldId::TrackTotal => {
            let Some(n) = parse_u32(v) else { return false };
            tag.set_track_total(n);
        }
        TagFieldId::DiscNumber => {
            let Some(n) = parse_u32(v) else { return false };
            tag.set_disk(n);
        }
        TagFieldId::DiscTotal => {
            let Some(n) = parse_u32(v) else { return false };
            tag.set_disk_total(n);
        }
        TagFieldId::Comment => {
            tag.insert(Frame::Comment(CommentFrame::new(TextEncoding::UTF8, *b"eng", String::new(), v.clone())));
        }
        TagFieldId::Lyrics => {
            tag.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(TextEncoding::UTF8, *b"eng", String::new(), v.clone())));
        }
        TagFieldId::Composer => set_frame(tag, "TCOM", v.clone()),
        TagFieldId::Conductor => set_frame(tag, "TPE3", v.clone()),
        TagFieldId::Work => set_frame(tag, "TIT1", v.clone()),
        TagFieldId::Movement => set_frame(tag, "MVNM", v.clone()),
        TagFieldId::MovementNumber => {
            let total = pair_part(tag.get_text(&FrameId::Valid(Cow::Borrowed("MVIN"))), true);
            let combined = match total {
                Some(tot) => format!("{}/{tot}", v.trim()),
                None => v.trim().to_string(),
            };
            set_frame(tag, "MVIN", combined);
        }
        TagFieldId::Label => set_frame(tag, "TPUB", v.clone()),
        TagFieldId::CatalogNumber => set_user_text_ci(tag, "CATALOGNUMBER", Some(v.clone())),
        TagFieldId::Producer => set_user_text_ci(tag, "PRODUCER", Some(v.clone())),
        TagFieldId::Engineer => set_user_text_ci(tag, "ENGINEER", Some(v.clone())),
        TagFieldId::Mastering => set_user_text_ci(tag, "MASTERING", Some(v.clone())),
        TagFieldId::Soloist => set_user_text_ci(tag, "SOLOIST", Some(v.clone())),
        TagFieldId::Orchestra => set_user_text_ci(tag, "ORCHESTRA", Some(v.clone())),
        TagFieldId::Isrc => set_frame(tag, "TSRC", v.clone()),
        TagFieldId::Barcode => set_user_text_ci(tag, "BARCODE", Some(v.clone())),
    }
    true
}

fn clear_id3_field(tag: &mut Id3v2Tag, f: TagFieldId) -> bool {
    let rm = |tag: &mut Id3v2Tag, id: &'static str| {
        let _ = tag.remove(&FrameId::Valid(Cow::Borrowed(id)));
    };
    match f {
        TagFieldId::Title => tag.remove_title(),
        TagFieldId::Artist => tag.remove_artist(),
        TagFieldId::AlbumArtist => rm(tag, "TPE2"),
        TagFieldId::Album => tag.remove_album(),
        TagFieldId::Genre => tag.remove_genre(),
        TagFieldId::Year => {
            rm(tag, "TDRC");
            rm(tag, "TYER");
        }
        TagFieldId::TrackNumber => tag.remove_track(),
        TagFieldId::TrackTotal => tag.remove_track_total(),
        TagFieldId::DiscNumber => tag.remove_disk(),
        TagFieldId::DiscTotal => tag.remove_disk_total(),
        TagFieldId::Comment => tag.remove_comment(),
        TagFieldId::Lyrics => rm(tag, "USLT"),
        TagFieldId::Composer => rm(tag, "TCOM"),
        TagFieldId::Conductor => rm(tag, "TPE3"),
        TagFieldId::Work => {
            rm(tag, "TIT1");
            set_user_text_ci(tag, "WORK", None);
        }
        TagFieldId::Movement => rm(tag, "MVNM"),
        TagFieldId::MovementNumber => rm(tag, "MVIN"),
        TagFieldId::Label => rm(tag, "TPUB"),
        TagFieldId::CatalogNumber => set_user_text_ci(tag, "CATALOGNUMBER", None),
        TagFieldId::Producer => set_user_text_ci(tag, "PRODUCER", None),
        TagFieldId::Engineer => set_user_text_ci(tag, "ENGINEER", None),
        TagFieldId::Mastering => set_user_text_ci(tag, "MASTERING", None),
        TagFieldId::Soloist => set_user_text_ci(tag, "SOLOIST", None),
        TagFieldId::Orchestra => set_user_text_ci(tag, "ORCHESTRA", None),
        TagFieldId::Isrc => rm(tag, "TSRC"),
        TagFieldId::Barcode => set_user_text_ci(tag, "BARCODE", None),
    }
    true
}
