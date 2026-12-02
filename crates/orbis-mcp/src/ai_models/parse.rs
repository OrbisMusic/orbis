use super::{AiEffortOption, AiModelEntry, format_effort_label};
use crate::ai_cli_runner::{is_safe_effort, is_safe_model_id};
use serde_json::Value;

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
        let Some((id_raw, label_raw)) = line.split_once('\t') else { continue };
        let (id, label) = (id_raw.trim(), label_raw.trim());
        if !is_safe_model_id(id) || label.is_empty() {
            continue;
        }
        let (family, effort_opt) = match label.rsplit_once(" (") {
            Some((fam, rest)) if rest.ends_with(')') => {
                let eff_txt = &rest[..rest.len() - 1];
                let norm = eff_txt.to_ascii_lowercase();
                let opt = is_safe_effort(&norm).then(|| (norm, format_effort_label(eff_txt)));
                (fam.trim().to_string(), opt)
            }
            _ => (label.to_string(), None),
        };
        if let Some(existing) = entries.iter_mut().find(|e| e.family == family) {
            if let Some((eid, elbl)) = effort_opt
                && !existing.efforts.iter().any(|x| x.effort_id == eid)
            {
                existing.efforts.push(AiEffortOption { effort_id: eid, label: elbl, model_id: id.to_string() });
            }
        } else {
            let efforts = effort_opt.map(|(eid, elbl)| vec![AiEffortOption { effort_id: eid, label: elbl, model_id: id.to_string() }]).unwrap_or_default();
            entries.push(AiModelEntry { family, default_model_id: id.to_string(), badge: None, efforts });
        }
    }
    for e in &mut entries {
        e.efforts.sort_by_key(|o| effort_rank(&o.effort_id));
        if let Some(fast) = e.efforts.first() {
            e.default_model_id = fast.model_id.clone();
        }
    }
    entries
}

pub fn parse_codex_models_cache(json_str: &str, configured_model: Option<&str>) -> Vec<AiModelEntry> {
    let mut out = Vec::new();
    let Ok(val) = serde_json::from_str::<Value>(json_str) else { return out };
    let Some(arr) = val.get("models").and_then(Value::as_array) else { return out };
    for m in arr {
        let slug = m.get("slug").and_then(Value::as_str).unwrap_or("").trim();
        if !is_safe_model_id(slug) {
            continue;
        }
        let vis = m.get("visibility").and_then(Value::as_str).unwrap_or("list");
        let is_cfg = configured_model.is_some_and(|c| c == slug);
        if vis != "list" && !is_cfg {
            continue;
        }
        let family = m.get("display_name").and_then(Value::as_str).unwrap_or(slug).to_string();
        let efforts = m
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .map(|lvls| {
                lvls.iter()
                    .filter_map(|l| {
                        let eff = l.get("effort").and_then(Value::as_str)?.trim();
                        if !is_safe_effort(eff) {
                            return None;
                        }
                        Some(AiEffortOption { effort_id: eff.to_ascii_lowercase(), label: format_effort_label(eff), model_id: slug.to_string() })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(AiModelEntry { family, default_model_id: slug.to_string(), badge: is_cfg.then(|| "Default".into()), efforts });
    }
    if let Some(cfg_m) = configured_model
        && is_safe_model_id(cfg_m)
        && !out.iter().any(|e| e.default_model_id == cfg_m)
    {
        let efforts = ["low", "medium", "high", "xhigh"]
            .into_iter()
            .map(|e| AiEffortOption { effort_id: e.into(), label: format_effort_label(e), model_id: cfg_m.to_string() })
            .collect();
        out.insert(0, AiModelEntry { family: cfg_m.to_string(), default_model_id: cfg_m.to_string(), badge: Some("Default".into()), efforts });
    }
    out
}

pub fn parse_api_models_json(val: &Value) -> Vec<AiModelEntry> {
    if let Some(arr) = val.get("data").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(|m| {
                let id = m.get("id").and_then(Value::as_str)?.trim();
                if !is_safe_model_id(id) {
                    return None;
                }
                let name = m.get("display_name").and_then(Value::as_str).unwrap_or(id);
                Some(AiModelEntry { family: name.to_string(), default_model_id: id.to_string(), badge: None, efforts: Vec::new() })
            })
            .take(30)
            .collect();
    }
    if let Some(arr) = val.get("models").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(|m| {
                let name = m.get("name").and_then(Value::as_str)?.trim();
                if !is_safe_model_id(name) {
                    return None;
                }
                Some(AiModelEntry { family: name.to_string(), default_model_id: name.to_string(), badge: Some("Local".into()), efforts: Vec::new() })
            })
            .take(30)
            .collect();
    }
    Vec::new()
}
