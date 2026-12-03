mod stream;

use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_control::GearProfileStore;
use orbis_mcp::ai_engine::ActiveBackend;
use orbis_mcp::ai_runtime::{AiLiveContext, register_mcp_in_cli};
use orbis_types::AiCliKind;

fn clean_meta(raw: &str, max_chars: usize) -> String {
    raw.chars().filter(|c| !c.is_control() && *c != '`').take(max_chars).collect()
}

pub(crate) fn compact_ai_preview(raw: &str, max_chars: usize) -> String {
    let body = raw.split_once("\n\n").filter(|(h, _)| h.trim_start().starts_with("**")).map(|(_, b)| b).unwrap_or(raw);
    let (mut out, mut n, mut sp) = (String::new(), 0usize, true);
    for ch in body.chars() {
        if matches!(ch, '*' | '`' | '#') {
            continue;
        }
        if ch.is_whitespace() {
            if !sp && n > 0 {
                out.push(' ');
                n += 1;
                sp = true;
            }
        } else {
            if n >= max_chars {
                out.push('…');
                break;
            }
            out.push(ch);
            n += 1;
            sp = false;
        }
    }
    out.trim_end().to_string()
}

impl OrbisApp {
    pub fn is_ai_configured(&self) -> bool {
        !matches!(self.ai_ui.active_backend(&self.session.ai), ActiveBackend::Offline)
    }

    pub fn active_ai_label(&self) -> String {
        match self.ai_ui.active_backend(&self.session.ai) {
            ActiveBackend::Cli(k) => match self.session.ai.cli_model(k) {
                Some(m) if !m.display_name.is_empty() => format!("{} · {}", k.label(), m.display_name),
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
                clean_meta(&t.title, 80),
                clean_meta(&t.artist, 80),
                clean_meta(&t.id, 64),
                clean_meta(&t.album, 80),
                clean_meta(&t.genre, 48),
                clean_meta(&t.format, 16),
                t.bit_depth,
                f64::from(t.sample_rate) / 1000.0
            )
        });
        let audio_output = format!(
            "{} @ {:.1} kHz (vol {}%, mode {:?}, exclusive={})",
            clean_meta(&self.audio.device_name, 80),
            f64::from(self.audio.device_rate) / 1000.0,
            self.session.volume,
            self.session.volume_mode,
            self.exclusive_mode
        );
        let dsp = &self.session.dsp;
        let bands: Vec<String> = dsp.bands.iter().take(16).map(|b| format!("{:.0}Hz:{:+.1}dB", b.freq_hz, b.gain_db)).collect();
        let dsp_summary = format!(
            "preset='{}', preamp={:+.1}dB, crossfeed={}, dither24={}, bands=[{}]",
            clean_meta(&dsp.preset_name, 48),
            dsp.preamp_db,
            dsp.crossfeed_enabled,
            dsp.dither_24bit,
            bands.join(", ")
        );
        // From what the pages already read: the library size and genre counts once the Tracks facets landed, and the rows of
        // the Tracks table on screen. The prompt is context, not an inventory.
        let facets = self.pages.facets();
        let total = facets.map(|f| f.total).or_else(|| self.pages.tracks.total()).unwrap_or(0);
        let genres = facets.map_or_else(Vec::new, |f| f.genres.iter().take(6).map(|(g, n)| format!("{}({n})", clean_meta(g, 32))).collect());
        let genre_str = genres.join(", ");
        let sample_tracks = (0..12)
            .filter_map(|n| self.pages.tracks.row(n))
            .map(|t| format!("{}={} - {}", clean_meta(&t.id, 48), clean_meta(&t.title, 60), clean_meta(&t.artist, 60)))
            .collect::<Vec<_>>()
            .join("; ");
        let library_summary = format!("{total} tracks; top genres: [{genre_str}]; sample tracks: [{sample_tracks}]");
        let gear_profiles = GearProfileStore::new().list().iter().map(|g| g.id.clone()).collect();
        AiLiveContext { now_playing, audio_output, dsp_summary, library_summary, gear_profiles }
    }

    pub fn ask_ai_with_prompt(&mut self, prompt: String, open_palette: bool, cx: &mut Context<'_, Self>) {
        if open_palette {
            self.input_text = prompt.clone();
            self.modal = Some(ModalKind::Search);
        }
        self.dispatch_ai_prompt(prompt, cx);
    }

    pub fn connect_cli_mcp(&mut self, kind: AiCliKind, cx: &mut Context<'_, Self>) {
        if self.ai_ui.testing {
            return;
        }
        let loc = self.session.locale;
        let Some(cli_bin) = self.ai_ui.clis.iter().find(|c| c.kind == kind).and_then(|c| c.binary_path.clone()) else {
            self.toast_error(tf(loc, "ai.cli_not_installed", &[("name", kind.label())]));
            return;
        };
        let Ok(orbis_bin) = std::env::current_exe() else {
            self.toast_error(t(loc, "ai.exe_not_found"));
            return;
        };
        self.ai_ui.testing = true;
        cx.spawn(async move |this, cx| {
            let res = cx.background_executor().spawn(async move { register_mcp_in_cli(kind, &cli_bin, &orbis_bin).map_err(|e| e.to_string()) }).await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.testing = false;
                match &res {
                    Ok(msg) => app.toast_success(msg.clone()),
                    Err(err) => app.toast_error(err.clone()),
                }
                app.ai_ui.last_test = Some(res);
                app.invalidate_each([Dirty::settings_page(), Dirty::Toast], cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::compact_ai_preview;

    #[test]
    fn compact_preview_strips_backend_header_markdown_and_newlines() {
        let raw = "**AGY · Gemini 4 Neon**\n\n### 1. Signal Path\n- `44.1 kHz` resampled to **48 kHz**";
        assert_eq!(compact_ai_preview(raw, 120), "1. Signal Path - 44.1 kHz resampled to 48 kHz");
        assert_eq!(compact_ai_preview("Explain signal path", 10), "Explain si…");
    }
}
