use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use orbis_types::{Credit, CreditRole, Movement, Work};
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Default)]
pub struct ExtractedTagGraph {
    pub label: String,
    pub credits: Vec<Credit>,
    pub work: Option<(Work, Movement)>,
    pub year: Option<u16>,
}

/// First plausible 4-digit year in a date tag ("1959", "1959-08-17", "17/08/1959").
fn parse_year(s: &str) -> Option<u16> {
    s.as_bytes().windows(4).find_map(|w| {
        let y: u16 = std::str::from_utf8(w).ok()?.parse().ok()?;
        w.iter().all(u8::is_ascii_digit).then_some(y).filter(|y| (1000..=2999).contains(y))
    })
}

/// Extracts real embedded `COMPOSER`, `CONDUCTOR`, `PRODUCER`, `ENGINEER`, `MASTERING`, `SOLOIST`, `LABEL`, and `WORK`/`MOVEMENT` tags via `lofty`.
pub fn extract_file_tag_graph(track_id: &str, artist: &str, title: &str, path: &Path) -> ExtractedTagGraph {
    let mut out = ExtractedTagGraph::default();
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return out;
    }
    let Ok(tagged) = Probe::open(path).and_then(Probe::read) else { return out; };
    let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else { return out; };

    let mut seen = HashSet::<(String, &'static str)>::new();
    let mut push_role = |key: ItemKey, role: CreditRole| {
        for raw in tag.get_strings(&key) {
            for person in split_people(raw) {
                if out.credits.len() >= 16 {
                    return;
                }
                if seen.insert((person.to_ascii_lowercase(), role.as_str())) {
                    out.credits.push(Credit { track_id: track_id.to_string(), person, role });
                }
            }
        }
    };

    out.year = [ItemKey::OriginalReleaseDate, ItemKey::RecordingDate, ItemKey::Year, ItemKey::ReleaseDate]
        .iter()
        .find_map(|k| tag.get_string(k).and_then(parse_year));

    push_role(ItemKey::Composer, CreditRole::Composer);
    push_role(ItemKey::Conductor, CreditRole::Conductor);
    push_role(ItemKey::Producer, CreditRole::Producer);
    push_role(ItemKey::Engineer, CreditRole::Engineer);
    push_role(ItemKey::MixEngineer, CreditRole::Engineer);
    // shortcut: lofty has no mastering/soloist ItemKey, so read the common Vorbis/APE/TXXX names; add MP4 freeform atoms if users report gaps.
    for key in ["MASTERING", "MASTERING ENGINEER", "MASTEREDBY"] {
        push_role(ItemKey::Unknown(key.to_string()), CreditRole::Mastering);
    }
    push_role(ItemKey::Unknown("SOLOIST".to_string()), CreditRole::Soloist);
    for key in ["ORCHESTRA", "ENSEMBLE"] {
        push_role(ItemKey::Unknown(key.to_string()), CreditRole::Orchestra);
    }
    push_role(ItemKey::Performer, CreditRole::Performer);
    push_role(ItemKey::Arranger, CreditRole::Arranger);

    if let Some(lbl) = tag
        .get_string(&ItemKey::Label)
        .or_else(|| tag.get_string(&ItemKey::Publisher))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.label = lbl.chars().take(128).collect();
        if seen.insert((out.label.to_ascii_lowercase(), CreditRole::Label.as_str())) {
            out.credits.push(Credit {
                track_id: track_id.to_string(),
                person: out.label.clone(),
                role: CreditRole::Label,
            });
        }
    }

    if let Some(work_title) = tag.get_string(&ItemKey::Work).map(str::trim).filter(|s| !s.is_empty()) {
        let composer = tag
            .get_string(&ItemKey::Composer)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(artist)
            .to_string();
        let catalog_no = tag
            .get_string(&ItemKey::CatalogNumber)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mv_title = tag
            .get_string(&ItemKey::Movement)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(title)
            .to_string();
        let mv_idx = tag
            .get_string(&ItemKey::MovementNumber)
            .and_then(|s| s.trim().split('/').next()?.parse::<u16>().ok())
            .unwrap_or(0); // 0 = unknown; build_ingest_batch gives it a free index
        let work_id = format!("work-{:x}", fnv1a_pair(&composer, work_title));
        out.work = Some((
            Work { id: work_id.clone(), title: work_title.to_string(), composer, catalog_no },
            Movement { work_id, index: mv_idx, title: mv_title, track_id: track_id.to_string() },
        ));
    }

    out
}

/// Splits on `;`, a spaced ` / ` and the user's extra separators; a bare `/` stays inside names like
/// "AC/DC" unless the user turned it on.
fn split_people(raw: &str) -> Vec<String> {
    crate::separators::split_values(raw)
        .into_iter()
        .flat_map(|s| s.split(" / "))
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 96)
        .map(str::to_string)
        .collect()
}

fn fnv1a_pair(a: &str, b: &str) -> u64 {
    crate::fnv1a(format!("{}::{}", a.to_ascii_lowercase(), b.to_ascii_lowercase()).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::{extract_file_tag_graph, parse_year, split_people};

    #[test]
    fn parses_years_from_common_date_shapes() {
        assert_eq!(parse_year("1959"), Some(1959));
        assert_eq!(parse_year("1959-08-17"), Some(1959));
        assert_eq!(parse_year("17/08/1959"), Some(1959));
        assert_eq!(parse_year("Op. 12"), None);
        assert_eq!(parse_year("0123"), None);
    }
    use lofty::config::WriteOptions;
    use lofty::id3::v2::Id3v2Tag;
    use lofty::tag::TagExt;
    use orbis_types::CreditRole;

    fn minimal_wav() -> Vec<u8> {
        let data = [0_u8; 882];
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16_u32.to_le_bytes());
        v.extend_from_slice(&[1, 0, 1, 0]); // PCM, mono
        v.extend_from_slice(&44_100_u32.to_le_bytes());
        v.extend_from_slice(&88_200_u32.to_le_bytes());
        v.extend_from_slice(&[2, 0, 16, 0]);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(&data);
        v
    }

    #[test]
    fn extracts_mastering_and_soloist_from_custom_tags() {
        let path = std::env::temp_dir().join(format!("orbis-tagcredits-{}.wav", std::process::id()));
        std::fs::write(&path, minimal_wav()).unwrap();
        // Real-world ID3 files carry these as TXXX frames (Picard/foobar style).
        let mut tag = Id3v2Tag::new();
        tag.insert_user_text("MASTERING".into(), "Bob Ludwig".into());
        tag.insert_user_text("SOLOIST".into(), "Hilary Hahn".into());
        tag.insert_user_text("ORCHESTRA".into(), "Berliner Philharmoniker".into());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        let got = extract_file_tag_graph("t1", "Artist", "Title", &path);
        let _ = std::fs::remove_file(&path);
        let has = |name: &str, role: CreditRole| got.credits.iter().any(|c| c.person == name && c.role == role);
        assert!(has("Bob Ludwig", CreditRole::Mastering), "{:?}", got.credits);
        assert!(has("Hilary Hahn", CreditRole::Soloist), "{:?}", got.credits);
        assert!(has("Berliner Philharmoniker", CreditRole::Orchestra), "{:?}", got.credits);
    }

    #[test]
    fn splits_multi_value_credit_tags_cleanly() {
        assert_eq!(
            split_people("Teo Macero ; Fred Plaut / Rudy Van Gelder"),
            vec!["Teo Macero", "Fred Plaut", "Rudy Van Gelder"]
        );
        assert_eq!(split_people("AC/DC; Brian Johnson"), vec!["AC/DC", "Brian Johnson"]);
    }
}
