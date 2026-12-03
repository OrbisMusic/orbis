use crate::i18n::tf;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_mcp::ai_runtime::{AiStreamEvent, run_ai_turn_stream_cancellable, visible_stream_markdown};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const MAX_AI_STREAM_BYTES: usize = 128 * 1024;

impl OrbisApp {
    pub fn stop_ai_prompt(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(flag) = self.engine_ui.ai_stop.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if self.engine_ui.ai_busy {
            self.engine_ui.ai_gen = self.engine_ui.ai_gen.wrapping_add(1);
            self.engine_ui.ai_busy = false;
            self.engine_ui.ai_started_at = None;
            self.engine_ui.ai_actions_pending = false;
            self.invalidate_each([Dirty::Layer(LayerKind::Modal), Dirty::settings_page(), Dirty::Toast], cx);
        }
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
        let cancel = Arc::new(AtomicBool::new(false));
        let run_gen = self.engine_ui.ai_gen.wrapping_add(1);
        self.engine_ui.ai_gen = run_gen;
        self.engine_ui.ai_stop = Some(Arc::clone(&cancel));
        self.engine_ui.ai_busy = true;
        self.engine_ui.ai_started_at = Some(std::time::Instant::now());
        self.engine_ui.ai_stream_backend = Some(label);
        self.engine_ui.ai_stream_raw.clear();
        self.engine_ui.ai_actions_pending = false;
        self.engine_ui.ai_reply = None;
        self.invalidate_each([Dirty::Layer(LayerKind::Modal), Dirty::settings_page()], cx);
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
            run_ai_turn_stream_cancellable(&core, &cfg, &clis, &ctx, &prompt, Some(cancel), emit).await;
        });

        cx.spawn(async move |this, cx| {
            let mut finished = false;
            while let Ok(ev) = rx.recv().await {
                let mut stale = false;
                match ev {
                    AiStreamEvent::Started { backend_label } => {
                        let _ = this.update(cx, |app, cx| {
                            if app.engine_ui.ai_gen != run_gen {
                                stale = true;
                                return;
                            }
                            app.engine_ui.ai_stream_backend = Some(backend_label);
                            app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
                        });
                    }
                    AiStreamEvent::Delta(chunk) => {
                        let _ = this.update(cx, |app, cx| {
                            if app.engine_ui.ai_gen != run_gen {
                                stale = true;
                                return;
                            }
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
                            if app.engine_ui.ai_gen != run_gen {
                                stale = true;
                                return;
                            }
                            let loc = app.session.locale;
                            app.engine_ui.ai_busy = false;
                            app.engine_ui.ai_stop = None;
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
                            app.invalidate_each(
                                [crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Toast],
                                cx,
                            );
                        });
                    }
                }
                if stale {
                    break;
                }
            }
            if !finished {
                let _ = this.update(cx, |app, cx| {
                    if app.engine_ui.ai_gen != run_gen {
                        return;
                    }
                    app.engine_ui.ai_busy = false;
                    app.engine_ui.ai_stop = None;
                    app.engine_ui.ai_started_at = None;
                    app.engine_ui.ai_actions_pending = false;
                    app.invalidate_each([Dirty::Layer(LayerKind::Modal), Dirty::settings_page()], cx);
                });
            }
        })
        .detach();
    }
}
