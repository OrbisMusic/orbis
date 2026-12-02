use orbis_types::{DspConfig, LensCriteria, OrbisCommand, PeqBand, PlaybackPolicy};

/// Deterministic `< 1ms` zero-LLM `/slash` command parser for `Cmd+K` and `orbis ctl`.
pub fn parse_slash_command(input: &str) -> Option<OrbisCommand> {
    let trimmed = input.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let cmd = parts.first()?.to_ascii_lowercase();
    let args = &parts[1..];

    match cmd.as_str() {
        "/play" => Some(OrbisCommand::Play),
        "/pause" => Some(OrbisCommand::Pause),
        "/toggle" => Some(OrbisCommand::TogglePlay),
        "/next" => Some(OrbisCommand::Next),
        "/prev" => Some(OrbisCommand::Prev),
        "/mute" => Some(OrbisCommand::SetMute { muted: true }),
        "/unmute" => Some(OrbisCommand::SetMute { muted: false }),
        "/vol" | "/volume" => {
            let v = args.first()?.parse::<u32>().ok()?.min(100) as u8;
            Some(OrbisCommand::SetVolume { volume: v })
        }
        "/seek" => {
            let secs = args.first()?.parse::<f64>().ok()?;
            Some(OrbisCommand::Seek { seconds: secs.max(0.0) })
        }
        "/peq" => parse_peq_args(args),
        "/lens" => Some(OrbisCommand::QueryLens { criteria: parse_lens_args(args) }),
        "/orbit" => {
            let seed = args.first().map(|s| (*s).to_string()).unwrap_or_default();
            let limit = args.get(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(15).min(100);
            Some(OrbisCommand::StartOrbitRadio { seed_track_id: seed, limit, policy: PlaybackPolicy::EnqueueNext })
        }
        "/edition" => {
            let cluster = args.first()?.to_string();
            let label = args.get(1..)?.join(" ");
            if label.is_empty() {
                return None;
            }
            Some(OrbisCommand::SwitchEdition { cluster_key: cluster, edition_label: label })
        }
        "/gear" => {
            let id = args.first()?.to_string();
            Some(OrbisCommand::ApplyGearProfile { profile_id: id })
        }
        "/deck" => {
            let name = args.first().copied().unwrap_or("studio-reference");
            if name.eq_ignore_ascii_case("reset") { Some(OrbisCommand::ResetDeckSafe) } else { Some(OrbisCommand::SwitchDeck { deck_id: name.to_string() }) }
        }
        "/search" => {
            let q = args.join(" ");
            if q.is_empty() {
                return None;
            }
            Some(OrbisCommand::Search { query: q, limit: 25 })
        }
        _ => None,
    }
}

fn parse_peq_args(args: &[&str]) -> Option<OrbisCommand> {
    let first = args.first()?.to_ascii_lowercase();
    match first.as_str() {
        "bypass" | "off" | "flat" => Some(OrbisCommand::ApplyDsp { config: DspConfig::default() }),
        "warm" | "night" => Some(OrbisCommand::ApplyDsp { config: DspConfig::warm_late_night() }),
        "ref" | "reference" => Some(OrbisCommand::ApplyDsp { config: DspConfig::studio_reference_eq() }),
        _ => {
            let freq = first.parse::<f64>().ok()?;
            let gain = args.get(1)?.parse::<f64>().ok()?;
            let q = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0);
            let band = PeqBand::peaking(freq, gain, q, true).clamped();
            let preamp = if band.gain_db > 0.0 { -(band.gain_db + 0.5) } else { 0.0 };
            Some(OrbisCommand::ApplyDsp {
                config: DspConfig {
                    preamp_db: preamp.clamp(-24.0, 0.0),
                    bands: vec![band],
                    crossfeed_enabled: false,
                    dither_24bit: true,
                    preset_name: format!("Custom {:.0}Hz {:+.1}dB", band.freq_hz, band.gain_db),
                    ..Default::default()
                },
            })
        }
    }
}

/// Parses Facet Lens tokens like `+Jazz -MP3 +LRA>=12 +SR>=96000`.
pub fn parse_lens_args(args: &[&str]) -> LensCriteria {
    let mut c = LensCriteria { exclude_hidden: true, online_only: true, limit: 25, ..Default::default() };
    for &tok in args {
        let low = tok.to_ascii_lowercase();
        if let Some(rest) = low.strip_prefix("+lra>=").or_else(|| low.strip_prefix("lra>=")) {
            if let Ok(v) = rest.parse::<f32>() {
                c.min_lra = Some(v);
            }
        } else if let Some(rest) = low.strip_prefix("+sr>=").or_else(|| low.strip_prefix("sr>=")) {
            if let Ok(v) = rest.parse::<u32>() {
                c.min_sample_rate = Some(v);
            }
        } else if let Some(rest) = low.strip_prefix("year>=") {
            c.min_year = rest.parse().ok();
        } else if let Some(rest) = low.strip_prefix("year<=") {
            c.max_year = rest.parse().ok();
        } else if let Some(rest) = low.strip_prefix("year:") {
            // "year:1959" or "year:1955-1965"
            let (a, b) = rest.split_once('-').unwrap_or((rest, rest));
            (c.min_year, c.max_year) = (a.parse().ok(), b.parse().ok());
        } else if let Some(rest) = low.strip_prefix("bpm>=") {
            c.min_bpm = rest.parse().ok();
        } else if let Some(rest) = low.strip_prefix("bpm<=") {
            c.max_bpm = rest.parse().ok();
        } else if let Some(rest) = low.strip_prefix("bpm:") {
            // "bpm:120" or "bpm:118-126"
            let (a, b) = rest.split_once('-').unwrap_or((rest, rest));
            (c.min_bpm, c.max_bpm) = (a.parse().ok(), b.parse().ok());
        } else if let Some(key) = tok.get(4..).filter(|_| low.starts_with("key:")).and_then(orbis_types::parse_key_token) {
            c.keys.push(key);
        } else if let Some(neg) = tok.strip_prefix('-') {
            let up = neg.to_ascii_uppercase();
            if matches!(up.as_str(), "MP3" | "AAC" | "OGG" | "FLAC" | "ALAC" | "WAV" | "DSF" | "DFF") {
                c.exclude_formats.push(up);
            } else {
                c.exclude_genres.push(neg.to_string());
            }
        } else if let Some(pos) = tok.strip_prefix('+') {
            let up = pos.to_ascii_uppercase();
            if matches!(up.as_str(), "MP3" | "AAC" | "OGG" | "FLAC" | "ALAC" | "WAV" | "DSF" | "DFF") {
                c.include_formats.push(up);
            } else {
                c.include_genres.push(pos.to_string());
            }
        } else {
            // Bare words are search terms; every one must match (title/artist/album/genre).
            let q = c.query.get_or_insert_with(String::new);
            if !q.is_empty() {
                q.push(' ');
            }
            q.push_str(tok);
        }
    }
    c
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lens_filters_are_case_insensitive_and_keep_genre_case() {
        let c = parse_lens_args(&["+lra>=12", "+Sr>=96000", "LRA>=8", "+Jazz"]);
        assert_eq!(c.min_lra, Some(8.0));
        assert_eq!(c.min_sample_rate, Some(96_000));
        assert_eq!(c.include_genres, vec!["Jazz"]);
    }

    #[test]
    fn lens_years_and_bare_search_words() {
        let c = parse_lens_args(&["miles", "+Jazz", "year:1955-1965", "kind"]);
        assert_eq!((c.min_year, c.max_year), (Some(1955), Some(1965)));
        assert_eq!(c.query.as_deref(), Some("miles kind"));
        let c = parse_lens_args(&["YEAR>=1970", "year<=1979"]);
        assert_eq!((c.min_year, c.max_year, c.query), (Some(1970), Some(1979), None));
        assert_eq!(parse_lens_args(&["year:1959"]).max_year, Some(1959));
    }

    #[test]
    fn lens_tempo_and_key_tokens() {
        let c = parse_lens_args(&["bpm:118-126", "key:Am", "KEY:F#m", "key:Bb", "key:Ebmajor", "key:H"]);
        assert_eq!((c.min_bpm, c.max_bpm), (Some(118.0), Some(126.0)));
        assert_eq!(c.keys, ["A minor", "F# minor", "A# major", "D# major"]);
        assert_eq!(c.query.as_deref(), Some("key:H"), "an unknown key stays a search word");
        let c = parse_lens_args(&["bpm>=90", "BPM<=100"]);
        assert_eq!((c.min_bpm, c.max_bpm), (Some(90.0), Some(100.0)));
    }

    #[test]
    fn volume_clamps_out_of_range_values() {
        assert_eq!(parse_slash_command("/vol 150"), Some(OrbisCommand::SetVolume { volume: 100 }));
        assert_eq!(parse_slash_command("/vol 256"), Some(OrbisCommand::SetVolume { volume: 100 }));
        assert_eq!(parse_slash_command("/vol 42"), Some(OrbisCommand::SetVolume { volume: 42 }));
        assert_eq!(parse_slash_command("/vol abc"), None);
    }
}
