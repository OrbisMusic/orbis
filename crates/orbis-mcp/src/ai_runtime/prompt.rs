use super::AiLiveContext;
use orbis_types::OrbisCommand;

pub(super) fn build_system_prompt(ctx: &AiLiveContext) -> String {
    let now = ctx.now_playing.as_deref().unwrap_or("Nothing playing");
    let gears = if ctx.gear_profiles.is_empty() {
        "studio-reference, late-night".into()
    } else {
        ctx.gear_profiles.join(", ")
    };
    format!(
        "You are Orbis Sonic Assistant inside Orbis Music. Be concise, direct, and reply in the user's language using clean Markdown (headings, bold, inline code, bullet lists).\n\
         LIVE STATE:\n- Now Playing: {now}\n- Output: {}\n- DSP: {}\n- Library: {}\n- Gear Profiles: {gears}\n\n\
         ONLY when the user asks to control playback, tune EQ/DSP, filter, search, curate radio, or switch deck, append ONE fenced block at the very end:\n\
         ```orbis-actions\n[{{\"cmd\":\"...\"}}]\n```\n\
         Valid cmds: play|pause|toggle_play|next|prev, set_volume(volume:0..100), set_mute(muted:bool), play_track(track_id,policy:\"enqueue_next\"), \
         start_orbit_radio(seed_track_id,limit:1..25,policy:\"enqueue_next\"), apply_gear_profile(profile_id), \
         apply_dsp(config:{{preset_name,preamp_db,crossfeed_enabled,dither_24bit,bands:[{{freq_hz,gain_db,q,enabled}}]}}), \
         query_lens(criteria:{{include_genres,exclude_formats,min_lra,min_sample_rate,exclude_hidden:true,online_only:true,limit:25}}), search(query,limit), switch_deck(deck_id).\n\
         PEQ rule: gain_db in [-15,15], preamp_db <= -(max_boost+0.5). Omit ```orbis-actions for pure Q&A.",
        ctx.audio_output, ctx.dsp_summary, ctx.library_summary
    )
}

pub(super) fn action_label(cmd: &OrbisCommand) -> String {
    match cmd {
        OrbisCommand::ApplyDsp { config } => format!("DSP: {}", config.preset_name),
        OrbisCommand::ApplyGearProfile { profile_id } => format!("Gear: {profile_id}"),
        OrbisCommand::StartOrbitRadio { limit, .. } => format!("Orbit Radio (+{limit})"),
        OrbisCommand::QueryLens { .. } => "Facet Lens".into(),
        OrbisCommand::Search { query, .. } => format!("Search: {query}"),
        OrbisCommand::PlayTrack { track_id, .. } => format!("Queue: {track_id}"),
        OrbisCommand::SetVolume { volume } => format!("Volume {volume}%"),
        OrbisCommand::SwitchDeck { deck_id } => format!("Deck: {deck_id}"),
        OrbisCommand::Play => "Play".into(),
        OrbisCommand::Pause => "Pause".into(),
        OrbisCommand::Next => "Next".into(),
        OrbisCommand::Prev => "Previous".into(),
        _ => "Action".into(),
    }
}
