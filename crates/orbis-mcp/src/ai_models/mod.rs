use serde_json::Value;

mod discover;
pub use discover::{discover_cli_models, fetch_api_models_sync, parse_api_models_json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiEffortOption {
    pub effort_id: String,
    pub label: String,
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModelEntry {
    pub family: String,
    pub default_model_id: String,
    pub badge: Option<String>,
    pub efforts: Vec<AiEffortOption>,
}

pub fn format_effort_label(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "xhigh" | "extra high" | "extra_high" => "Extra High".into(),
        "max" => "Max".into(),
        "ultra" => "Ultra".into(),
        other => {
            let mut cs = other.chars();
            match cs.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), cs.as_str()),
                None => String::new(),
            }
        }
    }
}

fn effort_rank(effort_id: &str) -> u8 {
    match effort_id {
        "low" => 0,
        "medium" => 1,
        "high" => 2,
        "xhigh" => 3,
        "max" => 4,
        "ultra" => 5,
        _ => 10,
    }
}

pub fn parse_agy_models_output(raw: &str) -> Vec<AiModelEntry> {
    let mut entries: Vec<AiModelEntry> = Vec::new();
    for line in raw.lines() {
        let Some((id_raw, label_raw)) = line.split_once('\t') else {
            continue;
        };
        let (id, label) = (id_raw.trim(), label_raw.trim());
        if id.is_empty() || label.is_empty() {
            continue;
        }
        let (family, effort_opt) = match label.rsplit_once(" (") {
            Some((fam, rest)) if rest.ends_with(')') => {
                let eff_txt = &rest[..rest.len() - 1];
                (
                    fam.trim().to_string(),
                    Some((eff_txt.to_ascii_lowercase(), format_effort_label(eff_txt))),
                )
            }
            _ => (label.to_string(), None),
        };
        if let Some(existing) = entries.iter_mut().find(|e| e.family == family) {
            if let Some((eid, elbl)) = effort_opt
                && !existing.efforts.iter().any(|x| x.effort_id == eid)
            {
                existing.efforts.push(AiEffortOption {
                    effort_id: eid,
                    label: elbl,
                    model_id: id.to_string(),
                });
            }
        } else {
            let efforts = effort_opt
                .map(|(eid, elbl)| {
                    vec![AiEffortOption {
                        effort_id: eid,
                        label: elbl,
                        model_id: id.to_string(),
                    }]
                })
                .unwrap_or_default();
            entries.push(AiModelEntry {
                family,
                default_model_id: id.to_string(),
                badge: None,
                efforts,
            });
        }
    }
    for e in &mut entries {
        e.efforts.sort_by_key(|o| effort_rank(&o.effort_id));
    }
    entries
}

pub fn parse_codex_models_cache(
    json_str: &str,
    configured_model: Option<&str>,
) -> Vec<AiModelEntry> {
    let mut out = Vec::new();
    let Ok(val) = serde_json::from_str::<Value>(json_str) else {
        return out;
    };
    let Some(arr) = val.get("models").and_then(Value::as_array) else {
        return out;
    };
    for m in arr {
        let slug = m.get("slug").and_then(Value::as_str).unwrap_or("").trim();
        if slug.is_empty() {
            continue;
        }
        let vis = m
            .get("visibility")
            .and_then(Value::as_str)
            .unwrap_or("list");
        let is_cfg = configured_model.is_some_and(|c| c == slug);
        if vis != "list" && !is_cfg {
            continue;
        }
        let family = m
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or(slug)
            .to_string();
        let efforts = m
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .map(|lvls| {
                lvls.iter()
                    .filter_map(|l| {
                        let eff = l.get("effort").and_then(Value::as_str)?.trim();
                        if eff.is_empty() {
                            return None;
                        }
                        Some(AiEffortOption {
                            effort_id: eff.to_ascii_lowercase(),
                            label: format_effort_label(eff),
                            model_id: slug.to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(AiModelEntry {
            family,
            default_model_id: slug.to_string(),
            badge: is_cfg.then(|| "Default".into()),
            efforts,
        });
    }
    if let Some(cfg_m) = configured_model
        && !cfg_m.is_empty()
        && !out.iter().any(|e| e.default_model_id == cfg_m)
    {
        let efforts = ["low", "medium", "high", "xhigh"]
            .into_iter()
            .map(|e| AiEffortOption {
                effort_id: e.into(),
                label: format_effort_label(e),
                model_id: cfg_m.to_string(),
            })
            .collect();
        out.insert(
            0,
            AiModelEntry {
                family: cfg_m.to_string(),
                default_model_id: cfg_m.to_string(),
                badge: Some("Default".into()),
                efforts,
            },
        );
    }
    out
}
