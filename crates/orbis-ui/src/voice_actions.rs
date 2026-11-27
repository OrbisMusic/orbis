use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use gpui::Context;
use orbis_mcp::{VoicePttController, record_isolated_wav};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

impl OrbisApp {
    /// Starts or stops real Push-to-Talk microphone capture isolated from the output DAC clock.
    pub fn toggle_voice_ptt(&mut self, cx: &mut Context<Self>) {
        if self.engine_ui.voice_listening {
            if let Some(stop) = self.engine_ui.voice_stop.take() {
                stop.store(true, Ordering::Relaxed);
            }
            self.engine_ui.voice_listening = false;
            return;
        }
        if self.engine_ui.voice_busy {
            return;
        }
        let loc = self.session.locale;
        let target = self.audio.current_target();
        let report = VoicePttController::default().check_isolation(&target);
        if !report.safe {
            self.engine_ui.ai_reply = Some(report.reason.clone());
            self.toast_error(report.reason);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.engine_ui.voice_session_id = self.engine_ui.voice_session_id.wrapping_add(1);
        let session_id = self.engine_ui.voice_session_id;
        self.engine_ui.voice_stop = Some(stop.clone());
        self.engine_ui.voice_listening = true;
        self.engine_ui.voice_busy = true;
        self.engine_ui.ai_reply = Some(tf(loc, "cmdk.voice_recording", &[("dac", &target.name)]));
        let (tx, rx) = async_channel::bounded(1);
        let dac_name = target.name.clone();
        std::thread::spawn(move || {
            let outcome = record_isolated_wav(&target, stop, Duration::from_millis(4_500)).map(|(mic, wav)| {
                let text_res = orbis_control::TokioRuntimeHost::start()
                    .and_then(|rt| rt.block_on(VoicePttController::default().transcribe_wav_local(wav, &target)));
                (mic, text_res)
            });
            let _ = tx.send_blocking(outcome);
        });
        cx.spawn(async move |this, cx| {
            let recv_res = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                if app.engine_ui.voice_session_id != session_id {
                    return;
                }
                let loc = app.session.locale;
                app.engine_ui.voice_listening = false;
                app.engine_ui.voice_busy = false;
                app.engine_ui.voice_stop = None;
                if let Ok(res) = recv_res {
                    match res {
                        Ok((mic, Ok(text))) if !text.is_empty() => {
                            app.input_text = text.clone();
                            app.engine_ui.ai_reply = Some(format!("[{mic}] {text}"));
                            app.run_slash_or_action(&text, cx);
                        }
                        Ok((mic, _)) => {
                            app.engine_ui.ai_reply = Some(tf(loc, "cmdk.voice_no_whisper", &[("input", &mic), ("dac", &dac_name)]));
                            app.toast_success(t(loc, "cmdk.voice_verified"));
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            app.engine_ui.ai_reply = Some(msg.clone());
                            app.toast_error(msg);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
