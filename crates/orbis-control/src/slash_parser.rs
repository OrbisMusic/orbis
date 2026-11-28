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
            let v = args.first()?.parse::<u8>().ok()?.min(100);
            Some(OrbisCommand::SetVolume { volume: v })
        }
        "/seek" => {
            let secs = args.first()?.parse::<f64>().ok()?;
            Some(OrbisCommand::Seek {
                seconds: secs.max(0.0),
            })
        }
        "/peq" => parse_peq_args(args),
        "/lens" => Some(OrbisCommand::QueryLens {
            criteria: parse_lens_args(args),
        }),
        "/orbit" => {
            let seed = args.first().map(|s| (*s).to_string()).unwrap_or_default();
            let limit = args
                .get(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(15)
                .min(100);
            Some(OrbisCommand::StartOrbitRadio {
                seed_track_id: seed,
                limit,
                policy: PlaybackPolicy::EnqueueNext,
            })
        }
        "/edition" => {
            let cluster = args.first()?.to_string();
            let label = args.get(1..)?.join(" ");
            if label.is_empty() {
                return None;
            }
            Some(OrbisCommand::SwitchEdition {
                cluster_key: cluster,
                edition_label: label,
            })
        }
        "/gear" => {
            let id = args.first()?.to_string();
            Some(OrbisCommand::ApplyGearProfile { profile_id: id })
        }
        "/deck" => {
            let name = args.first().copied().unwrap_or("studio-reference");
            if name.eq_ignore_ascii_case("reset") {
                Some(OrbisCommand::ResetDeckSafe)
            } else {
                Some(OrbisCommand::SwitchDeck {
                    deck_id: name.to_string(),
                })
            }
        }
        "/search" => {
            let q = args.join(" ");
            if q.is_empty() {
                return None;
            }
            Some(OrbisCommand::Search {
                query: q,
                limit: 25,
            })
        }
        _ => None,
    }
}

fn parse_peq_args(args: &[&str]) -> Option<OrbisCommand> {
    let first = args.first()?.to_ascii_lowercase();
    match first.as_str() {
        "bypass" | "off" | "flat" => Some(OrbisCommand::ApplyDsp {
            config: DspConfig::default(),
        }),
        "warm" | "night" => Some(OrbisCommand::ApplyDsp {
            config: DspConfig::warm_late_night(),
        }),
        "ref" | "reference" => Some(OrbisCommand::ApplyDsp {
            config: DspConfig::studio_reference_eq(),
        }),
        _ => {
            let freq = first.parse::<f64>().ok()?;
            let gain = args.get(1)?.parse::<f64>().ok()?;
            let q = args
                .get(2)
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(1.0);
            let band = PeqBand {
                freq_hz: freq,
                gain_db: gain,
                q,
                enabled: true,
            }
            .clamped();
            let preamp = if band.gain_db > 0.0 {
                -(band.gain_db + 0.5)
            } else {
                0.0
            };
            Some(OrbisCommand::ApplyDsp {
                config: DspConfig {
                    preamp_db: preamp.clamp(-24.0, 0.0),
                    bands: vec![band],
                    crossfeed_enabled: false,
                    dither_24bit: true,
                    loudness_norm: Default::default(),
                    preset_name: format!("Custom {:.0}Hz {:+.1}dB", band.freq_hz, band.gain_db),
                },
            })
        }
    }
}

/// Parses Facet Lens tokens like `+Jazz -MP3 +LRA>=12 +SR>=96000`.
pub fn parse_lens_args(args: &[&str]) -> LensCriteria {
    let mut c = LensCriteria {
        exclude_hidden: true,
        online_only: true,
        limit: 25,
        ..Default::default()
    };
    for &tok in args {
        if let Some(rest) = tok
            .strip_prefix("+LRA>=")
            .or_else(|| tok.strip_prefix("lra>="))
        {
            if let Ok(v) = rest.parse::<f32>() {
                c.min_lra = Some(v);
            }
        } else if let Some(rest) = tok
            .strip_prefix("+SR>=")
            .or_else(|| tok.strip_prefix("sr>="))
        {
            if let Ok(v) = rest.parse::<u32>() {
                c.min_sample_rate = Some(v);
            }
        } else if let Some(neg) = tok.strip_prefix('-') {
            let up = neg.to_ascii_uppercase();
            if matches!(
                up.as_str(),
                "MP3" | "AAC" | "OGG" | "FLAC" | "ALAC" | "WAV" | "DSF" | "DFF"
            ) {
                c.exclude_formats.push(up);
            } else {
                c.exclude_genres.push(neg.to_string());
            }
        } else if let Some(pos) = tok.strip_prefix('+') {
            let up = pos.to_ascii_uppercase();
            if matches!(
                up.as_str(),
                "MP3" | "AAC" | "OGG" | "FLAC" | "ALAC" | "WAV" | "DSF" | "DFF"
            ) {
                c.include_formats.push(up);
            } else {
                c.include_genres.push(pos.to_string());
            }
        }
    }
    c
}
