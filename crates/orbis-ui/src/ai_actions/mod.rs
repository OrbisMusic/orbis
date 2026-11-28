mod dispatch;

use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_control::GearProfileStore;
use orbis_mcp::ai_engine::ActiveBackend;
use orbis_mcp::ai_runtime::AiLiveContext;
use std::collections::BTreeMap;

impl OrbisApp {
    pub fn active_ai_label(&self) -> String {
        match self.ai_ui.active_backend(&self.session.ai) {
            ActiveBackend::Cli(k) => match self.session.ai.cli_model(k) {
                Some(m) if !m.display_name.is_empty() => {
                    format!("{} · {}", k.label(), m.display_name)
                }
                _ => k.label().into(),
            },
            ActiveBackend::Api(p) => p.label().into(),
            ActiveBackend::Offline => t(self.session.locale, "ai.offline").into(),
        }
    }

    pub fn build_ai_live_context(&self) -> AiLiveContext {
        let now_playing = self.current_track().map(|t| {
            format!(
                "{} — {} (id={}, album={}, genre={}, {} {}-bit/{:.1}kHz)",
                t.title,
                t.artist,
                t.id,
                t.album,
                t.genre,
                t.format,
                t.bit_depth,
                f64::from(t.sample_rate) / 1000.0
            )
        });
        let audio_output = format!(
            "{} @ {:.1} kHz (vol {}%, mode {:?}, exclusive={})",
            self.audio.device_name,
            f64::from(self.audio.device_rate) / 1000.0,
            self.session.volume,
            self.session.volume_mode,
            self.exclusive_mode
        );
        let dsp = &self.session.dsp;
        let bands: Vec<String> = dsp
            .bands
            .iter()
            .map(|b| format!("{:.0}Hz:{:+.1}dB", b.freq_hz, b.gain_db))
            .collect();
        let dsp_summary = format!(
            "preset='{}', preamp={:+.1}dB, crossfeed={}, dither24={}, bands=[{}]",
            dsp.preset_name,
            dsp.preamp_db,
            dsp.crossfeed_enabled,
            dsp.dither_24bit,
            bands.join(", ")
        );
        let mut genres: BTreeMap<&str, usize> = BTreeMap::new();
        for t in &self.tracks {
            if !t.genre.trim().is_empty() {
                *genres.entry(t.genre.as_str()).or_default() += 1;
            }
        }
        let mut top_genres: Vec<(&str, usize)> = genres.into_iter().collect();
        top_genres.sort_by(|a, b| b.1.cmp(&a.1));
        let genre_str = top_genres
            .into_iter()
            .take(6)
            .map(|(g, n)| format!("{g}({n})"))
            .collect::<Vec<_>>()
            .join(", ");
        let sample_tracks = self
            .tracks
            .iter()
            .take(12)
            .map(|t| format!("{}={} - {}", t.id, t.title, t.artist))
            .collect::<Vec<_>>()
            .join("; ");
        let library_summary = format!(
            "{} tracks; top genres: [{}]; sample tracks: [{}]",
            self.tracks.len(),
            genre_str,
            sample_tracks
        );
        let gear_profiles = GearProfileStore::new()
            .list()
            .into_iter()
            .map(|g| g.id.clone())
            .collect();
        AiLiveContext {
            now_playing,
            audio_output,
            dsp_summary,
            library_summary,
            gear_profiles,
        }
    }

    pub fn ask_ai_with_prompt(
        &mut self,
        prompt: String,
        open_palette: bool,
        cx: &mut Context<Self>,
    ) {
        if open_palette {
            self.input_text = prompt.clone();
            self.modal = Some(ModalKind::Search);
        }
        self.dispatch_ai_prompt(prompt, cx);
    }
}
