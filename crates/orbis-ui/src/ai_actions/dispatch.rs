use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_mcp::ai_runtime::{
    AiStreamEvent, register_mcp_in_cli, run_ai_turn_stream, visible_stream_markdown,
};
use orbis_types::AiCliKind;
use std::sync::Arc;

impl OrbisApp {
    pub fn dispatch_ai_prompt(&mut self, raw: String, cx: &mut Context<Self>) {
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
        self.engine_ui.ai_stream_backend = Some(label);
        self.engine_ui.ai_stream_raw.clear();
        self.engine_ui.ai_actions_pending = false;
        self.engine_ui.ai_reply = None;
        let core = self.remote_bridge.core_handle();
        let cfg = self.session.ai.clone();
        let clis = self.ai_ui.clis.clone();
        let ctx = self.build_ai_live_context();
        let prompt_for_hist = prompt.clone();
        let (tx, rx) = async_channel::unbounded::<AiStreamEvent>();
        let emit: Arc<dyn Fn(AiStreamEvent) + Send + Sync> = Arc::new(move |ev| {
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
                            cx.notify();
                        });
                    }
                    AiStreamEvent::Delta(chunk) => {
                        let _ = this.update(cx, |app, cx| {
                            app.engine_ui.ai_stream_raw.push_str(&chunk);
                            let (vis, in_actions) =
                                visible_stream_markdown(&app.engine_ui.ai_stream_raw);
                            app.engine_ui.ai_actions_pending = in_actions;
                            app.engine_ui.ai_reply = Some(vis.to_string());
                            cx.notify();
                        });
                    }
                    AiStreamEvent::Done(out) => {
                        finished = true;
                        let _ = this.update(cx, |app, cx| {
                            let loc = app.session.locale;
                            app.engine_ui.ai_busy = false;
                            app.engine_ui.ai_actions_pending = false;
                            app.engine_ui.ai_stream_backend = Some(out.backend_label.clone());
                            let header = if out.executed_actions.is_empty() {
                                format!("**{}**", out.backend_label)
                            } else {
                                format!(
                                    "**{}** · `{}`",
                                    out.backend_label,
                                    out.executed_actions.join(" · ")
                                )
                            };
                            let formatted = format!("{header}\n\n{}", out.reply);
                            app.engine_ui.ai_reply = Some(formatted.clone());
                            app.engine_ui
                                .ai_history
                                .push((prompt_for_hist.clone(), formatted));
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
                                app.toast_success(format!(
                                    "{}: {}",
                                    out.backend_label,
                                    out.executed_actions.join(" · ")
                                ));
                            } else {
                                app.notify_toast(tf(
                                    loc,
                                    "ai.replied",
                                    &[("name", &out.backend_label)],
                                ));
                            }
                            cx.notify();
                        });
                    }
                }
            }
            if !finished {
                let _ = this.update(cx, |app, cx| {
                    app.engine_ui.ai_busy = false;
                    app.engine_ui.ai_actions_pending = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn connect_cli_mcp(&mut self, kind: AiCliKind, cx: &mut Context<Self>) {
        if self.ai_ui.testing {
            return;
        }
        let loc = self.session.locale;
        let Some(cli_bin) = self
            .ai_ui
            .clis
            .iter()
            .find(|c| c.kind == kind)
            .and_then(|c| c.binary_path.clone())
        else {
            self.toast_error(tf(loc, "ai.cli_not_installed", &[("name", kind.label())]));
            return;
        };
        let Ok(orbis_bin) = std::env::current_exe() else {
            self.toast_error(t(loc, "ai.exe_not_found"));
            return;
        };
        self.ai_ui.testing = true;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { register_mcp_in_cli(kind, &cli_bin, &orbis_bin) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.ai_ui.testing = false;
                match &res {
                    Ok(msg) => app.toast_success(msg.clone()),
                    Err(err) => app.toast_error(err.clone()),
                }
                app.ai_ui.last_test = Some(res);
                cx.notify();
            });
        })
        .detach();
    }
}
