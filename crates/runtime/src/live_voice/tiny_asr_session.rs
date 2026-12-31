//! Sesión nativa de Modo Dive In / Dictado impulsada por **TinyASR** (Telegram, Rust puro, `$0`, ES+EN).
//!
//! Captura `cpal` solo-entrada -> `TinyAsrStream` (Silero VAD + Zipformer2 + EOU + TinyLID ES↔EN) ->
//! parciales en vivo bajo la mascota + reflejos `<10ms` + despacho directo al agente inteligente local.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::audio::AudioEngine;
use super::dive_router::{dispatch_dive_in_command, should_route_to_agent, try_fire_reflex_or_route};
use super::resample::pcm16le_to_f32;
use super::tools::RecentReflexCache;
use super::voice_reflex::{is_emergency_stop_utterance, is_fast_cut_reflex};
use super::{
    LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent, LiveVoiceMode,
    LiveVoiceState,
};
use crate::pc_overlay;
use crate::tiny_asr::{TinyAsrLanguage, TinyAsrStream, TinyAsrStreamEvent, shared_engine};

enum AsrMsg {
    Audio(Vec<u8>),
    Flush,
    Stop,
}

struct DiveHudGuard(bool);
impl Drop for DiveHudGuard {
    fn drop(&mut self) {
        pc_overlay::set_voice_cursor_pulse(false);
        if self.0 {
            pc_overlay::set_dive_in_pet_hud(false);
            pc_overlay::notify_stop_pc_control(false);
        }
    }
}

pub(super) async fn run_tiny_asr_session(
    mut cfg: LiveVoiceConfig,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let initial_dive = initial_ctx.pc_control_enabled;
    let _hud_guard = DiveHudGuard(initial_dive);
    if initial_dive {
        pc_overlay::set_dive_in_pet_hud(true);
    }
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));

    // 1. Load or download TinyASR ES+EN+Silero VAD+TinyLID once on a blocking thread.
    let ev_dl = ev_tx.clone();
    let engine = match tokio::task::spawn_blocking(move || {
        shared_engine(move |file, pct| {
            let _ = ev_dl.send(LiveVoiceEvent::ModelDownloadProgress {
                file: file.to_string(),
                pct,
            });
            if pct == 0 || pct == 100 || pct % 25 == 0 {
                let _ = ev_dl.send(LiveVoiceEvent::Notice(format!(
                    "TinyASR · {file} ({pct}%)"
                )));
            }
        })
    })
    .await
    {
        Ok(Ok(eng)) => eng,
        Ok(Err(err)) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(format!("TinyASR: {err}")));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            return;
        }
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(format!("TinyASR init error: {err}")));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            return;
        }
    };

    // 2. Open unified cpal input-only microphone stream (never fails if speakers are absent).
    // Dive In always starts with mic open immediately and silent (no TTS/voice replies).
    let (mic_tx, mic_rx) = flume::bounded::<Vec<u8>>(96);
    let initial_mic_on = true;
    let audio = match AudioEngine::start_with_options(
        mic_tx,
        initial_mic_on,
        false,
        true,
    ) {
        Ok(a) => a,
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(err));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            return;
        }
    };

    // 3. Dedicated TinyASR streaming worker thread (keeps tokio select responsive at <10ms).
    let (asr_tx, asr_rx) = flume::bounded::<AsrMsg>(128);
    let (res_tx, res_rx) = flume::unbounded::<TinyAsrStreamEvent>();
    let asr_thread = std::thread::Builder::new()
        .name("cockpit-tinyasr-stream".into())
        .spawn(move || {
            let Ok(mut stream) = TinyAsrStream::new(engine, TinyAsrLanguage::AutoEsEn, true) else {
                return;
            };
            while let Ok(msg) = asr_rx.recv() {
                match msg {
                    AsrMsg::Audio(pcm) => {
                        let f32s = pcm16le_to_f32(&pcm);
                        for ev in stream.push(&f32s) {
                            let _ = res_tx.send(ev);
                        }
                    }
                    AsrMsg::Flush => {
                        for ev in stream.flush_utterance() {
                            let _ = res_tx.send(ev);
                        }
                    }
                    AsrMsg::Stop => break,
                }
            }
        })
        .ok();

    let shared_ctx = Arc::new(Mutex::new(initial_ctx));
    let reflex_cache = Arc::new(RecentReflexCache::new());
    let mut mic_active = initial_mic_on;
    pc_overlay::set_voice_cursor_pulse(initial_dive && mic_active);

    let _ = ev_tx.send(LiveVoiceEvent::Notice(
        "TinyASR ES/EN listo ($0 local)".into(),
    ));
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));

    let mut rms_tick = tokio::time::interval(Duration::from_millis(66));
    rms_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut stable_partial: Option<(String, std::time::Instant)> = None;
    let mut fast_cut_fired: Option<(String, std::time::Instant)> = None;
    let mut suppress_flush_final: Option<std::time::Instant> = None;

    loop {
        tokio::select! {
            cmd = cmd_rx.recv_async() => match cmd {
                Ok(LiveVoiceCommand::Stop) | Err(_) => break,
                Ok(LiveVoiceCommand::SetMicActive(on)) => {
                    let was_on = std::mem::replace(&mut mic_active, on);
                    audio.set_mic_enabled(on);
                    let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                    pc_overlay::set_voice_cursor_pulse(pc_ok && on);
                    if was_on && !on {
                        let _ = asr_tx.try_send(AsrMsg::Flush);
                    }
                }
                Ok(LiveVoiceCommand::SetMode(mode)) => {
                    cfg.mode = mode;
                    let was_on = mic_active;
                    mic_active = mode == LiveVoiceMode::Continuous;
                    audio.set_mic_enabled(mic_active);
                    let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                    pc_overlay::set_voice_cursor_pulse(pc_ok && mic_active);
                    if was_on && !mic_active {
                        let _ = asr_tx.try_send(AsrMsg::Flush);
                    }
                }
                Ok(LiveVoiceCommand::SetComputerControl(on)) => {
                    cfg.voice_computer_control = on;
                    if let Ok(mut g) = shared_ctx.lock() {
                        g.pc_control_enabled = on;
                    }
                    pc_overlay::set_dive_in_pet_hud(on);
                    pc_overlay::set_voice_cursor_pulse(on && mic_active);
                }
                Ok(LiveVoiceCommand::UpdateContext(next)) => {
                    if let Ok(mut g) = shared_ctx.lock() {
                        *g = *next;
                    }
                }
                Ok(LiveVoiceCommand::ResumePcControl) => {
                    pc_overlay::clear_pc_control_abort();
                    pc_overlay::resume_pc_control();
                    let _ = ev_tx.send(LiveVoiceEvent::Notice("Dive In reanudado.".into()));
                }
                Ok(LiveVoiceCommand::SetFastReflexes(on)) => cfg.voice_fast_reflexes = on,
                Ok(LiveVoiceCommand::SetScreenVision(on)) => cfg.screen_vision_enabled = on,
                Ok(LiveVoiceCommand::SetGuideOnly(on)) => {
                    cfg.guide_only = on;
                    pc_overlay::set_guide_only(on);
                }
                Ok(LiveVoiceCommand::SetDryRun(on)) => {
                    cfg.dry_run = on;
                    pc_overlay::set_dry_run(on);
                }
                Ok(LiveVoiceCommand::SetDiveInSilent(on)) => cfg.dive_in_silent = on,
                Ok(LiveVoiceCommand::SetDiveInDelegateToAgent(on)) => cfg.dive_in_delegate_to_agent = on,
                Ok(LiveVoiceCommand::SetBlackoutApps(apps)) => {
                    cfg.privacy_blackout_apps = apps.clone();
                    super::screen_stream::set_custom_blackout_apps(apps);
                }
                Ok(LiveVoiceCommand::SetSpeakerMuted(m)) => audio.set_speaker_muted(m),
                Ok(LiveVoiceCommand::SetEchoGuard(g)) => audio.set_echo_guard(g),
                Ok(LiveVoiceCommand::SendText(txt)) => {
                    let clean = txt.trim();
                    if !clean.is_empty() {
                        let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(clean.to_string()));
                        let _ = try_fire_reflex_or_route(clean, &cfg, &shared_ctx, &reflex_cache, &ev_tx);
                    }
                }
            },
            Ok(bytes) = mic_rx.recv_async() => {
                if mic_active {
                    let _ = asr_tx.try_send(AsrMsg::Audio(bytes));
                }
            }
            Ok(asr_ev) = res_rx.recv_async() => match asr_ev {
                TinyAsrStreamEvent::Partial(partial) => {
                    let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                    if pc_ok
                        && cfg.voice_fast_reflexes
                        && is_emergency_stop_utterance(&partial)
                        && pc_overlay::load_state().active
                    {
                        pc_overlay::abort_pc_control("Dive In: detener");
                        let _ = ev_tx.send(LiveVoiceEvent::Notice("Freno de emergencia activado.".into()));
                    }
                    if partial.trim().is_empty() {
                        stable_partial = None;
                    } else if stable_partial.as_ref().is_none_or(|(p, _)| p != &partial) {
                        stable_partial = Some((partial.clone(), std::time::Instant::now()));
                    }
                    let _ = ev_tx.send(LiveVoiceEvent::InputPartial(partial));
                }
                TinyAsrStreamEvent::Final { text, .. } => {
                    stable_partial = None;
                    let clean = text.trim();
                    if clean.is_empty() {
                        continue;
                    }
                    if let Some(at) = suppress_flush_final.take()
                        && at.elapsed() <= Duration::from_millis(1_500)
                    {
                        fast_cut_fired = None;
                        let _ = ev_tx.send(LiveVoiceEvent::InputPartial(String::new()));
                        continue;
                    }
                    if let Some((ref fired, at)) = fast_cut_fired
                        && at.elapsed() <= Duration::from_millis(2_000)
                        && (fired.eq_ignore_ascii_case(clean)
                            || super::voice_reflex::fold_latin_diacritics(fired)
                                .trim_matches(|c: char| !c.is_alphanumeric())
                                == super::voice_reflex::fold_latin_diacritics(clean)
                                    .trim_matches(|c: char| !c.is_alphanumeric()))
                    {
                        fast_cut_fired = None;
                        let _ = ev_tx.send(LiveVoiceEvent::InputPartial(String::new()));
                        continue;
                    }
                    fast_cut_fired = None;
                    let _ = ev_tx.send(LiveVoiceEvent::InputPartial(String::new()));
                    let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(clean.to_string()));
                    let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                    if pc_ok {
                        if !try_fire_reflex_or_route(clean, &cfg, &shared_ctx, &reflex_cache, &ev_tx)
                            && should_route_to_agent(clean)
                        {
                            let ctx_c = Arc::clone(&shared_ctx);
                            let ev_c = ev_tx.clone();
                            let (guide, dry, u) = (cfg.guide_only, cfg.dry_run, clean.to_string());
                            tokio::task::spawn_blocking(move || {
                                if let Err(err) = dispatch_dive_in_command(&u, &ctx_c, guide, dry, &ev_c) {
                                    let _ = ev_c.send(LiveVoiceEvent::Notice(err));
                                }
                            });
                        }
                    } else {
                        // Non-Dive-In TinyASR voice session: send spoken message directly to active chat.
                        let snap = shared_ctx.lock().ok().map(|g| g.clone());
                        let project = snap.as_ref().map(|c| c.working_dir.to_string_lossy().to_string()).filter(|s| !s.is_empty());
                        let tid = snap.as_ref().and_then(|c| c.thread_id.clone());
                        let prompt = clean.to_string();
                        let ev_c = ev_tx.clone();
                        tokio::task::spawn_blocking(move || {
                            if crate::offload::dispatch_local_dive_in(&prompt, project.as_deref(), tid.as_deref(), true).is_ok() {
                                let _ = ev_c.send(LiveVoiceEvent::ToolDispatched {
                                    tool: "dispatch_to_cockpit".into(),
                                    summary: prompt.chars().take(72).collect(),
                                });
                            }
                        });
                    }
                }
            },
            _ = rms_tick.tick() => {
                let level = if mic_active { audio.rms_level() } else { 0.0 };
                let _ = ev_tx.send(LiveVoiceEvent::AudioLevel(level));
                // Opensky-style 260ms fast-cut: fire closed local reflexes as soon as the partial
                // stabilizes for >=260ms instead of waiting for the full EOU pause.
                let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                if pc_ok
                    && mic_active
                    && cfg.voice_fast_reflexes
                    && !cfg.guide_only
                    && !cfg.dry_run
                    && let Some((ref partial_txt, since)) = stable_partial
                    && since.elapsed() >= Duration::from_millis(260)
                    && is_fast_cut_reflex(partial_txt)
                {
                    let cmd_txt = partial_txt.clone();
                    stable_partial = None;
                    let now = std::time::Instant::now();
                    fast_cut_fired = Some((cmd_txt.clone(), now));
                    suppress_flush_final = Some(now);
                    let _ = ev_tx.send(LiveVoiceEvent::InputPartial(String::new()));
                    let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(cmd_txt.clone()));
                    let _ = try_fire_reflex_or_route(&cmd_txt, &cfg, &shared_ctx, &reflex_cache, &ev_tx);
                    let _ = asr_tx.try_send(AsrMsg::Flush);
                }
            }
        }
    }

    let _ = asr_tx.try_send(AsrMsg::Stop);
    if let Some(h) = asr_thread {
        let _ = h.join();
    }
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Disconnected));
}
