use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_control::GearProfileStore;
use orbis_mcp::ai_engine::ActiveBackend;
use orbis_mcp::ai_runtime::{AiLiveContext, AiStreamEvent, register_mcp_in_cli, run_ai_turn_stream, visible_stream_markdown};
use orbis_types::AiCliKind;
use std::sync::Arc;

const MAX_AI_STREAM_BYTES: usize = 128 * 1024;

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

    pub fn dispatch_ai_prompt(&mut self, raw: String, cx: &mut Context<'_, Self>) {
        let prompt = raw.trim().to_string();
        if prompt.is_empty() || self.engine_ui.ai_busy {
            return;
        }
        if prompt.starts_with('/') {
            self.run_slash_or_action(&prompt, cx);
            return;
        }
        let label = self.active_ai_label();
        self.engine_ui.ai_busy = true;
        self.engine_ui.ai_started_at = Some(std::time::Instant::now());
        self.engine_ui.ai_stream_backend = Some(label);
        self.engine_ui.ai_stream_raw.clear();
        self.engine_ui.ai_actions_pending = false;
        self.engine_ui.ai_reply = None;
        self.invalidate(Dirty::Layer(LayerKind::Modal), cx);
        let core = self.remote_bridge.core_handle();
        let cfg = self.session.ai.clone();
        let clis = self.ai_ui.clis.clone();
        let ctx = self.build_ai_live_context();
        let prompt_for_hist = prompt.clone();
        let (tx, rx) = async_channel::bounded::<AiStreamEvent>(128);
        let emit: Arc<dyn Fn(AiStreamEvent) + Send + Sync> = Arc::new(move |ev| {
            // Reserve 8 slots for Started/Done so Delta bursts can never drop completion events.
            if matches!(ev, AiStreamEvent::Delta(_)) && tx.len() >= 120 {
                return;
            }
            let _ = tx.try_send(ev);
        });

        self.remote_bridge.spawn_bg(async move {
            run_ai_turn_stream(&core, &cfg, &clis, &ctx, &prompt, emit).await;
        });

        cx.spawn(async move |this, cx| {
            let mut finished = false;
            while let Ok(ev) = rx.recv().await {
                match ev {
                    AiStreamEvent::Started { backend_label } => {
                        let _ = this.update(cx, |app, cx| {
                            app.engine_ui.ai_stream_backend = Some(backend_label);
                            app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
                        });
                    }
                    AiStreamEvent::Delta(chunk) => {
                        let _ = this.update(cx, |app, cx| {
                            if app.engine_ui.ai_stream_raw.len().saturating_add(chunk.len()) <= MAX_AI_STREAM_BYTES {
                                app.engine_ui.ai_stream_raw.push_str(&chunk);
                            }
                            let (vis, in_actions) = visible_stream_markdown(&app.engine_ui.ai_stream_raw);
                            app.engine_ui.ai_actions_pending = in_actions;
                            app.engine_ui.ai_reply = Some(vis.to_string());
                            app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
                        });
                    }
                    AiStreamEvent::Done(out) => {
                        finished = true;
                        let _ = this.update(cx, |app, cx| {
                            let loc = app.session.locale;
                            app.engine_ui.ai_busy = false;
                            app.engine_ui.ai_started_at = None;
                            app.engine_ui.ai_actions_pending = false;
                            app.engine_ui.ai_stream_backend = Some(out.backend_label.clone());
                            let header = if out.executed_actions.is_empty() {
                                format!("**{}**", out.backend_label)
                            } else {
                                format!("**{}** · `{}`", out.backend_label, out.executed_actions.join(" · "))
                            };
                            let formatted = format!("{header}\n\n{}", out.reply);
                            app.engine_ui.ai_reply = Some(formatted.clone());
                            app.engine_ui.ai_history.push((prompt_for_hist.clone(), formatted));
                            if app.engine_ui.ai_history.len() > 3 {
                                app.engine_ui.ai_history.remove(0);
                            }
                            if let Some(hits) = out.search_hits {
                                app.engine_ui.search_hits = hits;
                            }
                            if let Some(lens) = out.lens_result {
                                app.engine_ui.lens_result = Some(lens);
                                app.modal = Some(ModalKind::FacetLens);
                            }
                            if out.reply.starts_with("AI error:") {
                                app.toast_error(out.reply);
                            } else if !out.executed_actions.is_empty() {
                                app.toast_success(format!("{}: {}", out.backend_label, out.executed_actions.join(" · ")));
                            } else {
                                app.notify_toast(tf(loc, "ai.replied", &[("name", &out.backend_label)]));
                            }
                            cx.notify();
                        });
                    }
                }
            }
            if !finished {
                let _ = this.update(cx, |app, cx| {
                    app.engine_ui.ai_busy = false;
                    app.engine_ui.ai_started_at = None;
                    app.engine_ui.ai_actions_pending = false;
                    app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
                });
            }
        })
        .detach();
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
