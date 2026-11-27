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
}

/// Extracts real embedded `COMPOSER`, `CONDUCTOR`, `PRODUCER`, `ENGINEER`, `LABEL`, and `WORK`/`MOVEMENT` tags via `lofty`.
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

    push_role(ItemKey::Composer, CreditRole::Composer);
    push_role(ItemKey::Conductor, CreditRole::Conductor);
    push_role(ItemKey::Producer, CreditRole::Producer);
    push_role(ItemKey::Engineer, CreditRole::Engineer);
    push_role(ItemKey::MixEngineer, CreditRole::Engineer);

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
            .unwrap_or(1);
        let work_id = format!("work-{:x}", fnv1a_pair(&composer, work_title));
        out.work = Some((
            Work { id: work_id.clone(), title: work_title.to_string(), composer, catalog_no },
            Movement { work_id, index: mv_idx, title: mv_title, track_id: track_id.to_string() },
        ));
    }

    out
}

fn split_people(raw: &str) -> Vec<String> {
    raw.split([';', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 96)
        .map(str::to_string)
        .collect()
}

fn fnv1a_pair(a: &str, b: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for byte in a.to_ascii_lowercase().as_bytes().iter().chain(b"::").chain(b.to_ascii_lowercase().as_bytes()) {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::split_people;

    #[test]
    fn splits_multi_value_credit_tags_cleanly() {
        assert_eq!(
            split_people("Teo Macero ; Fred Plaut / Rudy Van Gelder"),
            vec!["Teo Macero", "Fred Plaut", "Rudy Van Gelder"]
        );
    }
}
