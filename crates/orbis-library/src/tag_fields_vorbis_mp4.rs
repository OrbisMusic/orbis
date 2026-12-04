use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
use lofty::ogg::VorbisComments;
use lofty::tag::Accessor;
use orbis_types::{FieldEdit, TagFieldId};
use std::borrow::Cow;

fn vorbis_keys(f: TagFieldId) -> &'static [&'static str] {
    match f {
        TagFieldId::Title => &["TITLE"],
        TagFieldId::Artist => &["ARTIST"],
        TagFieldId::AlbumArtist => &["ALBUMARTIST", "ALBUM ARTIST"],
        TagFieldId::Album => &["ALBUM"],
        TagFieldId::Genre => &["GENRE"],
        TagFieldId::Year => &["DATE", "YEAR"],
        TagFieldId::TrackNumber => &["TRACKNUMBER"],
        TagFieldId::TrackTotal => &["TRACKTOTAL", "TOTALTRACKS"],
        TagFieldId::DiscNumber => &["DISCNUMBER"],
        TagFieldId::DiscTotal => &["DISCTOTAL", "TOTALDISCS"],
        TagFieldId::Comment => &["COMMENT", "DESCRIPTION"],
        TagFieldId::Lyrics => &["LYRICS", "UNSYNCEDLYRICS"],
        TagFieldId::Composer => &["COMPOSER"],
        TagFieldId::Conductor => &["CONDUCTOR"],
        TagFieldId::Work => &["WORK"],
        TagFieldId::Movement => &["MOVEMENTNAME"],
        TagFieldId::MovementNumber => &["MOVEMENT"],
        TagFieldId::Label => &["LABEL", "ORGANIZATION", "PUBLISHER"],
        TagFieldId::CatalogNumber => &["CATALOGNUMBER"],
        TagFieldId::Producer => &["PRODUCER"],
        TagFieldId::Engineer => &["ENGINEER", "MIXER"],
        TagFieldId::Mastering => &["MASTERING", "MASTERING ENGINEER", "MASTEREDBY"],
        TagFieldId::Soloist => &["SOLOIST"],
        TagFieldId::Orchestra => &["ORCHESTRA", "ENSEMBLE"],
        TagFieldId::Isrc => &["ISRC"],
        TagFieldId::Barcode => &["BARCODE"],
    }
}

pub(crate) fn read_vorbis_field(tag: &VorbisComments, f: TagFieldId) -> Option<String> {
    if f == TagFieldId::Genre {
        let joined: Vec<&str> = tag.get_all("GENRE").map(str::trim).filter(|s| !s.is_empty()).collect();
        return (!joined.is_empty()).then(|| joined.join("; "));
    }
    vorbis_keys(f).iter().find_map(|k| tag.get(k)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn apply_vorbis_field(tag: &mut VorbisComments, f: TagFieldId, edit: &FieldEdit<String>) -> bool {
    let keys = vorbis_keys(f);
    match edit {
        FieldEdit::Keep => false,
        FieldEdit::Clear => {
            for k in keys {
                let _ = tag.remove(k).count();
            }
            true
        }
        FieldEdit::Set(v) => {
            for k in keys {
                let _ = tag.remove(k).count();
            }
            tag.insert(keys[0].to_string(), v.clone());
            true
        }
    }
}

fn ilst_ident(f: TagFieldId) -> Option<AtomIdent<'static>> {
    Some(match f {
        TagFieldId::Title => AtomIdent::Fourcc(*b"\xa9nam"),
        TagFieldId::Artist => AtomIdent::Fourcc(*b"\xa9ART"),
        TagFieldId::AlbumArtist => AtomIdent::Fourcc(*b"aART"),
        TagFieldId::Album => AtomIdent::Fourcc(*b"\xa9alb"),
        TagFieldId::Genre => AtomIdent::Fourcc(*b"\xa9gen"),
        TagFieldId::Year => AtomIdent::Fourcc(*b"\xa9day"),
        TagFieldId::Comment => AtomIdent::Fourcc(*b"\xa9cmt"),
        TagFieldId::Lyrics => AtomIdent::Fourcc(*b"\xa9lyr"),
        TagFieldId::Composer => AtomIdent::Fourcc(*b"\xa9wrt"),
        TagFieldId::Work => AtomIdent::Fourcc(*b"\xa9wrk"),
        TagFieldId::Movement => AtomIdent::Fourcc(*b"\xa9mvn"),
        TagFieldId::MovementNumber => AtomIdent::Fourcc(*b"\xa9mvi"),
        TagFieldId::Conductor => freeform("CONDUCTOR"),
        TagFieldId::Label => freeform("LABEL"),
        TagFieldId::CatalogNumber => freeform("CATALOGNUMBER"),
        TagFieldId::Producer => freeform("PRODUCER"),
        TagFieldId::Engineer => freeform("ENGINEER"),
        TagFieldId::Mastering => freeform("MASTERING"),
        TagFieldId::Soloist => freeform("SOLOIST"),
        TagFieldId::Orchestra => freeform("ORCHESTRA"),
        TagFieldId::Isrc => freeform("ISRC"),
        TagFieldId::Barcode => freeform("BARCODE"),
        TagFieldId::TrackNumber | TagFieldId::TrackTotal | TagFieldId::DiscNumber | TagFieldId::DiscTotal => return None,
    })
}

const fn freeform(name: &'static str) -> AtomIdent<'static> {
    AtomIdent::Freeform { mean: Cow::Borrowed("com.apple.iTunes"), name: Cow::Borrowed(name) }
}

pub(crate) fn read_ilst_field(tag: &Ilst, f: TagFieldId) -> Option<String> {
    let raw = match f {
        TagFieldId::TrackNumber => tag.track().map(|n| n.to_string()),
        TagFieldId::TrackTotal => tag.track_total().map(|n| n.to_string()),
        TagFieldId::DiscNumber => tag.disk().map(|n| n.to_string()),
        TagFieldId::DiscTotal => tag.disk_total().map(|n| n.to_string()),
        _ => {
            let ident = ilst_ident(f)?;
            tag.get(&ident).and_then(|a| {
                a.data().find_map(|d| match d {
                    AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.clone()),
                    AtomData::SignedInteger(n) => Some(n.to_string()),
                    AtomData::UnsignedInteger(n) => Some(n.to_string()),
                    _ => None,
                })
            })
        }
    };
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) fn apply_ilst_field(tag: &mut Ilst, f: TagFieldId, edit: &FieldEdit<String>) -> bool {
    match (f, edit) {
        (_, FieldEdit::Keep) => false,
        (TagFieldId::TrackNumber, FieldEdit::Set(v)) => v.trim().parse::<u32>().is_ok_and(|n| {
            tag.set_track(n);
            true
        }),
        (TagFieldId::TrackNumber, FieldEdit::Clear) => {
            tag.remove_track();
            true
        }
        (TagFieldId::TrackTotal, FieldEdit::Set(v)) => v.trim().parse::<u32>().is_ok_and(|n| {
            tag.set_track_total(n);
            true
        }),
        (TagFieldId::TrackTotal, FieldEdit::Clear) => {
            tag.remove_track_total();
            true
        }
        (TagFieldId::DiscNumber, FieldEdit::Set(v)) => v.trim().parse::<u32>().is_ok_and(|n| {
            tag.set_disk(n);
            true
        }),
        (TagFieldId::DiscNumber, FieldEdit::Clear) => {
            tag.remove_disk();
            true
        }
        (TagFieldId::DiscTotal, FieldEdit::Set(v)) => v.trim().parse::<u32>().is_ok_and(|n| {
            tag.set_disk_total(n);
            true
        }),
        (TagFieldId::DiscTotal, FieldEdit::Clear) => {
            tag.remove_disk_total();
            true
        }
        (TagFieldId::MovementNumber, FieldEdit::Set(v)) => {
            let Ok(n) = v.trim().parse::<i32>() else { return false };
            tag.replace_atom(Atom::new(AtomIdent::Fourcc(*b"\xa9mvi"), AtomData::SignedInteger(n)));
            true
        }
        (_, FieldEdit::Set(v)) => {
            let Some(ident) = ilst_ident(f) else { return false };
            tag.replace_atom(Atom::new(ident, AtomData::UTF8(v.clone())));
            true
        }
        (_, FieldEdit::Clear) => {
            let Some(ident) = ilst_ident(f) else { return false };
            let _ = tag.remove(&ident).count();
            true
        }
    }
}
