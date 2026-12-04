use crate::Result;
use crate::tag_editor::write_tag_atomically;
use lofty::config::WriteOptions;
use lofty::id3::v2::Id3v2Tag;
use lofty::tag::TagExt;
use orbis_db::dsf_id3::inspect_dsf_layout;
pub use orbis_db::dsf_id3::read_dsf_id3v2;
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::SystemTime;

pub(crate) fn write_dsf_id3v2(dest: &Path, before: (u64, SystemTime), edit: impl FnOnce(&mut Id3v2Tag) -> bool) -> Result<()> {
    let mut existing = read_dsf_id3v2(dest)?.unwrap_or_default();
    if !edit(&mut existing) {
        return Ok(());
    }
    let mut id3_bytes = Vec::new();
    if !existing.is_empty() {
        existing.dump_to(&mut id3_bytes, WriteOptions::default())?;
    }
    write_tag_atomically(dest, before, move |tmp| {
        let mut f = OpenOptions::new().read(true).write(true).open(tmp)?;
        let layout = inspect_dsf_layout(&mut f)?;
        f.set_len(layout.audio_end)?;
        f.seek(SeekFrom::Start(layout.audio_end))?;
        if !id3_bytes.is_empty() {
            f.write_all(&id3_bytes)?;
        }
        let new_total = layout.audio_end + id3_bytes.len() as u64;
        let new_meta_off = if id3_bytes.is_empty() { 0 } else { layout.audio_end };
        f.seek(SeekFrom::Start(12))?;
        f.write_all(&new_total.to_le_bytes())?;
        f.write_all(&new_meta_off.to_le_bytes())?;
        f.sync_all()?;
        Ok(())
    })
}
