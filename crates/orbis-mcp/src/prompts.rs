use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpPromptDef {
    pub name: String,
    pub description: String,
    pub arguments: Vec<McpPromptArg>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpPromptArg {
    pub name: String,
    pub description: String,
    pub required: bool,
}

pub fn builtin_prompts() -> Vec<McpPromptDef> {
    vec![
        McpPromptDef {
            name: "acoustic-gear-calibrator".into(),
            description: "Calibrate 64-bit Parametric EQ, safe anti-clip preamp headroom, HeadSpace binaural crossfeed, and per-DAC resync delay for a headphone or speaker model.".into(),
            arguments: vec![
                McpPromptArg { name: "gear_model".into(), description: "Headphone, IEM, or speaker model (e.g. Sennheiser HD 650)".into(), required: true },
                McpPromptArg { name: "target_curve".into(), description: "Harman, Diffuse Field, or Warm Late-Night".into(), required: false },
            ],
        },
        McpPromptDef {
            name: "edition-mastering-auditor".into(),
            description: "Compare multiple editions (CD, Hi-Res, DSD) of an album cluster using EBU R128 Loudness Range (LRA) and True Peak to recommend the highest-fidelity master.".into(),
            arguments: vec![
                McpPromptArg { name: "album_query".into(), description: "Album title or cluster key to audit".into(), required: true },
            ],
        },
        McpPromptDef {
            name: "sonic-curator".into(),
            description: "Curate a seamless listening session combining Facet Lens histograms and Orbit Radio 64-D Mel similarity without interrupting active playback.".into(),
            arguments: vec![
                McpPromptArg { name: "mood".into(), description: "Listening context or sonic mood (e.g. late night acoustic jazz)".into(), required: true },
            ],
        },
    ]
}

pub fn render_prompt_messages(name: &str, arg: Option<&str>) -> Option<String> {
    let target = arg.unwrap_or("current session");
    match name {
        "acoustic-gear-calibrator" => Some(format!(
            "Calibrate Orbis 64-bit Matrix DSP for '{target}'. Read orbis://fidelity-ledger first. \
             Keep every PEQ band within [-15, +15] dB, set negative preamp >= -(max_positive_boost + 0.5) dB to avoid clipping, \
             and never alter DoP frames without switching volume mode to Dsp64Bit. Apply via configure_dsp_peq."
        )),
        "edition-mastering-auditor" => Some(format!(
            "Audit all pressings of '{target}'. Query Facet Lens and album editions, compare LRA (prefer DR 12+ dynamic masters \
             with True Peak <= -1.0 dBTP over loudness-war remasters), and switch to the winning edition with switch_edition."
        )),
        "sonic-curator" => Some(format!(
            "Curate a session for '{target}'. Start with query_facet_lens (exclude Hidden tracks and lossy formats when lossless exists), \
             then expand via start_orbit_radio using policy='enqueue_next' so active playback is never interrupted."
        )),
        _ => None,
    }
}
