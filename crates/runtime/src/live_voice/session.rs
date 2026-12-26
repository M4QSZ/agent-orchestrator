//! Máquina de estados de Voz en Vivo, ciclo WebSocket + reconexión `sessionResumption`
//! y ejecución asíncrona (`NON_BLOCKING`) de `dispatch_to_cockpit`.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;

use super::audio::AudioEngine;
use super::protocol::{
    LiveVoiceAuth, ServerDirective, build_audio_chunk_message, build_audio_stream_end_message,
    build_setup_message, build_text_input_message, build_tool_response_message,
    build_video_frame_message, build_ws_url_for_auth, parse_server_message, redact_api_key,
};
use super::screen_stream;
use super::tools::{RecentReflexCache, spawn_live_tool};
use super::{
    LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent, LiveVoiceMode,
    LiveVoiceState, resolve_api_key,
};

static RUSTLS_INIT: Once = Once::new();
const MAX_RESUMPTION_RECONNECTS: usize = 6;

/// Controlador no bloqueante que la UI GPUI retiene mientras Live Voice está activo.
pub struct LiveVoiceHandle {
    cmd_tx: flume::Sender<LiveVoiceCommand>,
    pub events: flume::Receiver<LiveVoiceEvent>,
}

impl LiveVoiceHandle {
    pub fn send(&self, cmd: LiveVoiceCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn stop(&self) {
        let _ = self.cmd_tx.send(LiveVoiceCommand::Stop);
    }
}

impl Drop for LiveVoiceHandle {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(LiveVoiceCommand::Stop);
    }
}

/// Arranca una sesión nativa de Voz en Vivo en un hilo ligero con runtime Tokio propio (~20 MB RAM).
/// Usa clave BYOK (`GEMINI_API_KEY`) si está configurada; de lo contrario solicita un token efímero
/// gestionado mediante la licencia `ckpt2` activa de Cockpit Cloud/Pro/Teams.
pub fn start_session(
    cfg: LiveVoiceConfig,
    ctx: LiveVoiceContext,
) -> Result<LiveVoiceHandle, String> {
    let byok_key = resolve_api_key(&cfg).ok().map(|(k, _)| k);
    let lic = crate::license::load_license();
    let managed_lic = if lic.can_use_managed_voice() {
        Some(lic)
    } else {
        None
    };
    if byok_key.is_none() && managed_lic.is_none() {
        return Err(resolve_api_key(&cfg).unwrap_err());
    }
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });

    let (cmd_tx, cmd_rx) = flume::unbounded::<LiveVoiceCommand>();
    let (ev_tx, ev_rx) = flume::unbounded::<LiveVoiceEvent>();

    std::thread::Builder::new()
        .name("cockpit-live-voice".into())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                let _ = ev_tx.send(LiveVoiceEvent::Error("No se pudo iniciar Tokio para Live Voice.".into()));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                return;
            };
            rt.block_on(run_session_loop(cfg, byok_key, managed_lic, ctx, cmd_rx, ev_tx));
        })
        .map_err(|e| format!("No se pudo iniciar el hilo de Voz en Vivo: {e}"))?;

    Ok(LiveVoiceHandle { cmd_tx, events: ev_rx })
}

async fn run_session_loop(
    mut cfg: LiveVoiceConfig,
    byok_key: Option<String>,
    managed_lic: Option<crate::license::StoredLicense>,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));
    let (mut auth, mut managed_session_info, mut fallback_managed_lic) = if let Some(key) = byok_key {
        (LiveVoiceAuth::ApiKey(key), None, managed_lic)
    } else if let Some(lic) = managed_lic {
        match crate::license::request_managed_voice_token(&lic) {
            Ok(grant) => {
                if !grant.model.trim().is_empty() {
                    cfg.model = grant.model.clone();
                }
                let sid = grant.session_id.clone();
                (
                    LiveVoiceAuth::EphemeralToken {
                        token: grant.auth_token,
                        ws_endpoint: grant.ws_endpoint,
                        session_id: grant.session_id,
                    },
                    Some((lic, sid, std::time::Instant::now())),
                    None,
                )
            }
            Err(err) => {
                let _ = ev_tx.send(LiveVoiceEvent::Error(err));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                return;
            }
        }
    } else {
        let _ = ev_tx.send(LiveVoiceEvent::Error("Falta GEMINI_API_KEY (BYOK) o licencia Cockpit Cloud/Pro.".into()));
        let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
        return;
    };

    let (mic_tx, mic_rx) = flume::bounded::<Vec<u8>>(64);
    let initial_mic_on = cfg.mode == LiveVoiceMode::Continuous;
    let audio = match AudioEngine::start(mic_tx, initial_mic_on, cfg.speaker_echo_guard) {
        Ok(engine) => engine,
        Err(err) => {
            if let Some((lic, sid, started)) = managed_session_info {
                crate::license::report_managed_voice_usage(&lic, &sid, started.elapsed().as_secs());
            }
            let _ = ev_tx.send(LiveVoiceEvent::Error(err));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            return;
        }
    };

    let shared_ctx = Arc::new(Mutex::new(initial_ctx));
    let mut mic_active = initial_mic_on;
    let mut resumption_handle: Option<String> = None;
    let mut reconnects = 0usize;

    loop {
        let outcome = run_single_ws(
            &mut cfg,
            &auth,
            &audio,
            &shared_ctx,
            &mut mic_active,
            &mut resumption_handle,
            &mic_rx,
            &cmd_rx,
            &ev_tx,
        )
        .await;

        match outcome {
            ConnOutcome::Stopped => break,
            ConnOutcome::Reconnect(reason) => {
                reconnects += 1;
                if reconnects > MAX_RESUMPTION_RECONNECTS {
                    let _ = ev_tx.send(LiveVoiceEvent::Error("Se alcanzó el máximo de reconexiones de Voz en Vivo.".into()));
                    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                    break;
                }
                let _ = ev_tx.send(LiveVoiceEvent::Notice(format!("Reconectando sesión ({reason})…")));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));

                // Managed Voice ephemeral tokens are short-lived (<=5m) for zero-subsidy security:
                // settle the previous lease and mint a fresh token before reconnecting.
                if let Some((lic, prev_sid, prev_started)) = managed_session_info.take() {
                    crate::license::report_managed_voice_usage(&lic, &prev_sid, prev_started.elapsed().as_secs());
                    let refreshed_lic = crate::license::load_license();
                    let next_lic = if refreshed_lic.has_token() { refreshed_lic } else { lic };
                    match crate::license::request_managed_voice_token(&next_lic) {
                        Ok(grant) => {
                            if !grant.model.trim().is_empty() {
                                cfg.model = grant.model.clone();
                            }
                            let sid = grant.session_id.clone();
                            auth = LiveVoiceAuth::EphemeralToken {
                                token: grant.auth_token,
                                ws_endpoint: grant.ws_endpoint,
                                session_id: grant.session_id,
                            };
                            managed_session_info = Some((next_lic, sid, std::time::Instant::now()));
                        }
                        Err(err) => {
                            let _ = ev_tx.send(LiveVoiceEvent::Error(err));
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                            audio.clear_playback();
                            return;
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(450)).await;
            }
            ConnOutcome::Fatal(err) => {
                if matches!(auth, LiveVoiceAuth::ApiKey(_))
                    && let Some(lic) = fallback_managed_lic.take()
                {
                    let _ = ev_tx.send(LiveVoiceEvent::Notice(
                        "Clave BYOK falló — cambiando a Voz en Vivo gestionada de Cockpit…".into(),
                    ));
                    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));
                    match crate::license::request_managed_voice_token(&lic) {
                        Ok(grant) => {
                            if !grant.model.trim().is_empty() {
                                cfg.model = grant.model.clone();
                            }
                            let sid = grant.session_id.clone();
                            auth = LiveVoiceAuth::EphemeralToken {
                                token: grant.auth_token,
                                ws_endpoint: grant.ws_endpoint,
                                session_id: grant.session_id,
                            };
                            managed_session_info = Some((lic, sid, std::time::Instant::now()));
                            resumption_handle = None;
                            continue;
                        }
                        Err(managed_err) => {
                            let combined = format!(
                                "{} (fallback gestionado también falló: {managed_err})",
                                redact_api_key(&err, auth.secret())
                            );
                            let _ = ev_tx.send(LiveVoiceEvent::Error(combined));
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                            audio.clear_playback();
                            return;
                        }
                    }
                }
                let _ = ev_tx.send(LiveVoiceEvent::Error(redact_api_key(&err, auth.secret())));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                if let Some((lic, sid, started)) = managed_session_info.take() {
                    crate::license::report_managed_voice_usage(&lic, &sid, started.elapsed().as_secs());
                }
                audio.clear_playback();
                return;
            }
        }
    }

    if let Some((lic, sid, started)) = managed_session_info.take() {
        crate::license::report_managed_voice_usage(&lic, &sid, started.elapsed().as_secs());
    }
    crate::pc_overlay::set_voice_cursor_pulse(false);
    audio.clear_playback();
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Disconnected));
}

enum ConnOutcome {
    Stopped,
    Reconnect(String),
    Fatal(String),
}

#[allow(clippy::too_many_arguments)]
async fn run_single_ws(
    cfg: &mut LiveVoiceConfig,
    auth: &LiveVoiceAuth,
    audio: &AudioEngine,
    shared_ctx: &Arc<Mutex<LiveVoiceContext>>,
    mic_active: &mut bool,
    resumption_handle: &mut Option<String>,
    mic_rx: &flume::Receiver<Vec<u8>>,
    cmd_rx: &flume::Receiver<LiveVoiceCommand>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> ConnOutcome {
    let url = build_ws_url_for_auth(auth);
    let (ws_stream, _) = match tokio_tungstenite::connect_async(&url).await {
        Ok(pair) => pair,
        Err(e) => return ConnOutcome::Fatal(format!("Conexión Gemini Live falló: {e}")),
    };
    let (mut ws_tx, mut ws_rx) = ws_stream.split();

    let setup_msg = build_setup_message(cfg, resumption_handle.as_deref());
    if let Err(e) = ws_tx.send(Message::Text(setup_msg.to_string().into())).await {
        return ConnOutcome::Fatal(format!("Error enviando setup Live API: {e}"));
    }

    let (tool_tx, tool_rx) = flume::unbounded::<(String, String, Value)>();
    let (video_tx, video_rx) = flume::bounded::<Vec<u8>>(4);
    let reflex_cache = Arc::new(RecentReflexCache::new());
    let cancelled_ids: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let mut setup_complete = false;
    let mut active_tools = 0usize;
    let mut current_turn_input = String::new();
    let mut turn_reflex_fired = false;
    let mut vision_tick = tokio::time::interval(Duration::from_millis(2200));
    vision_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut vision_capture_in_flight = false;

    loop {
        tokio::select! {
            cmd = cmd_rx.recv_async() => {
                match cmd {
                    Ok(LiveVoiceCommand::Stop) | Err(_) => {
                        let _ = ws_tx.close().await;
                        return ConnOutcome::Stopped;
                    }
                    Ok(LiveVoiceCommand::SetMicActive(on)) => {
                        let was_on = std::mem::replace(mic_active, on);
                        audio.set_mic_enabled(on);
                        crate::pc_overlay::set_voice_cursor_pulse(on && cfg.voice_computer_control);
                        if was_on && !on && setup_complete {
                            let _ = ws_tx.send(Message::Text(build_audio_stream_end_message().to_string().into())).await;
                        }
                    }
                    Ok(LiveVoiceCommand::SetSpeakerMuted(muted)) => {
                        audio.set_speaker_muted(muted);
                    }
                    Ok(LiveVoiceCommand::SetMode(mode)) => {
                        cfg.mode = mode;
                        let next_on = mode == LiveVoiceMode::Continuous;
                        let was_on = std::mem::replace(mic_active, next_on);
                        audio.set_mic_enabled(next_on);
                        if was_on && !next_on && setup_complete {
                            let _ = ws_tx.send(Message::Text(build_audio_stream_end_message().to_string().into())).await;
                        }
                    }
                    Ok(LiveVoiceCommand::SetEchoGuard(guard)) => {
                        cfg.speaker_echo_guard = guard;
                        audio.set_echo_guard(guard);
                    }
                    Ok(LiveVoiceCommand::SetComputerControl(on)) => {
                        cfg.voice_computer_control = on;
                        if let Ok(mut g) = shared_ctx.lock() {
                            g.pc_control_enabled = on;
                        }
                        crate::pc_overlay::set_voice_cursor_pulse(on && *mic_active);
                    }
                    Ok(LiveVoiceCommand::SetScreenVision(on)) => {
                        cfg.screen_vision_enabled = on;
                        if on && setup_complete && cfg.voice_computer_control {
                            let vtx = video_tx.clone();
                            tokio::task::spawn_blocking(move || {
                                if let Ok(Some(jpeg)) = screen_stream::capture_adaptive_live_frame(true) {
                                    let _ = vtx.try_send(jpeg);
                                }
                            });
                        }
                    }
                    Ok(LiveVoiceCommand::SetGuideOnly(on)) => {
                        cfg.guide_only = on;
                        crate::pc_overlay::set_guide_only(on);
                    }
                    Ok(LiveVoiceCommand::SendText(txt)) => {
                        let clean = txt.trim();
                        if !clean.is_empty() && setup_complete {
                            let msg = build_text_input_message(clean);
                            if let Err(e) = ws_tx.send(Message::Text(msg.to_string().into())).await {
                                return ConnOutcome::Reconnect(format!("envío texto: {e}"));
                            }
                            let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(clean.to_string()));
                        }
                    }
                    Ok(LiveVoiceCommand::UpdateContext {
                        thread_id,
                        working_dir,
                        pc_control_enabled,
                    }) => {
                        if let Ok(mut g) = shared_ctx.lock() {
                            g.thread_id = thread_id;
                            g.working_dir = working_dir;
                            g.pc_control_enabled = pc_control_enabled && cfg.voice_computer_control;
                        }
                    }
                }
            }
            pcm = mic_rx.recv_async(), if setup_complete && *mic_active => {
                if let Ok(bytes) = pcm
                    && let Err(e) = ws_tx.send(Message::Text(build_audio_chunk_message(&bytes).to_string().into())).await
                {
                    return ConnOutcome::Reconnect(format!("envío audio: {e}"));
                }
            }
            _ = vision_tick.tick(), if setup_complete && cfg.screen_vision_enabled && cfg.voice_computer_control && !vision_capture_in_flight => {
                let pc_ok = shared_ctx.lock().ok().is_none_or(|g| g.pc_control_enabled);
                if pc_ok {
                    vision_capture_in_flight = true;
                    let vtx = video_tx.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Ok(Some(jpeg)) = screen_stream::capture_adaptive_live_frame(false) {
                            let _ = vtx.try_send(jpeg);
                        }
                    });
                }
            }
            jpeg = video_rx.recv_async(), if setup_complete => {
                vision_capture_in_flight = false;
                if let Ok(bytes) = jpeg
                    && !bytes.is_empty()
                    && let Err(e) = ws_tx.send(Message::Text(build_video_frame_message(&bytes).to_string().into())).await
                {
                    return ConnOutcome::Reconnect(format!("envío video: {e}"));
                }
            }
            tool_done = tool_rx.recv_async() => {
                if let Ok((call_id, name, payload)) = tool_done {
                    active_tools = active_tools.saturating_sub(1);
                    let cancelled = cancelled_ids.lock().map(|mut s| s.remove(&call_id)).unwrap_or(false);
                    if !cancelled {
                        let resp = build_tool_response_message(&call_id, &name, payload, "WHEN_IDLE");
                        if let Err(e) = ws_tx.send(Message::Text(resp.to_string().into())).await {
                            return ConnOutcome::Reconnect(format!("toolResponse: {e}"));
                        }
                    }
                    if active_tools == 0 && !audio.is_playing() {
                        let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                    }
                }
            }
            incoming = ws_rx.next() => {
                let raw_text = match incoming {
                    Some(Ok(Message::Text(txt))) => txt.to_string(),
                    Some(Ok(Message::Binary(bin))) => String::from_utf8_lossy(&bin).to_string(),
                    Some(Ok(Message::Ping(p))) => { let _ = ws_tx.send(Message::Pong(p)).await; continue; }
                    Some(Ok(Message::Close(f))) => {
                        let r = format_ws_close_frame(f.as_ref());
                        return if resumption_handle.is_some() { ConnOutcome::Reconnect(r) } else { ConnOutcome::Fatal(format!("Sesión cerrada por Gemini Live: {r}")) };
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => {
                        return if resumption_handle.is_some() { ConnOutcome::Reconnect(format!("red: {e}")) } else { ConnOutcome::Fatal(format!("Error WebSocket Gemini Live: {e}")) };
                    }
                    None => return if resumption_handle.is_some() { ConnOutcome::Reconnect("fin de stream".into()) } else { ConnOutcome::Stopped },
                };

                for dir in parse_server_message(&raw_text) {
                    match dir {
                        ServerDirective::SetupComplete => {
                            setup_complete = true;
                            crate::pc_overlay::set_voice_cursor_pulse(*mic_active && cfg.voice_computer_control);
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                        }
                        ServerDirective::AudioPcm24k(bytes) => {
                            audio.push_pcm24k(&bytes);
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Speaking));
                        }
                        ServerDirective::InputTranscript(txt) => {
                            if !current_turn_input.is_empty() && !txt.starts_with(char::is_whitespace) {
                                current_turn_input.push(' ');
                            }
                            current_turn_input.push_str(&txt);
                            if cfg.voice_fast_reflexes {
                                if super::voice_reflex::is_emergency_stop_utterance(&txt)
                                    || super::voice_reflex::is_emergency_stop_utterance(&current_turn_input)
                                {
                                    crate::pc_overlay::abort_pc_control("Voz en Vivo: detener");
                                    turn_reflex_fired = true;
                                    let _ = ev_tx.send(LiveVoiceEvent::Notice(
                                        "Emergency voice stop triggered.".into(),
                                    ));
                                } else if !turn_reflex_fired
                                    && cfg.voice_computer_control
                                    && !cfg.guide_only
                                    && shared_ctx.lock().ok().is_none_or(|g| g.pc_control_enabled)
                                    && let Some(reflex) =
                                        super::voice_reflex::parse_voice_reflex(&current_turn_input)
                                {
                                    turn_reflex_fired = true;
                                    reflex_cache.record(&reflex);
                                    let ev_tx_clone = ev_tx.clone();
                                    tokio::task::spawn_blocking(move || {
                                        if let Ok(msg) =
                                            super::voice_reflex::execute_voice_reflex(&reflex)
                                        {
                                            let _ = ev_tx_clone.send(LiveVoiceEvent::ToolDispatched {
                                                tool: "voice_reflex".into(),
                                                summary: msg,
                                            });
                                        }
                                    });
                                }
                            }
                            let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(txt));
                        }
                        ServerDirective::OutputTranscript(txt) => {
                            current_turn_input.clear();
                            turn_reflex_fired = false;
                            let _ = ev_tx.send(LiveVoiceEvent::OutputTranscript(txt));
                        }
                        ServerDirective::Interrupted => {
                            audio.clear_playback();
                            current_turn_input.clear();
                            turn_reflex_fired = false;
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                        }
                        ServerDirective::TurnComplete => {
                            current_turn_input.clear();
                            turn_reflex_fired = false;
                            if active_tools == 0 {
                                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                            }
                        }
                        ServerDirective::InteractionStatus(status) => {
                            if status.eq_ignore_ascii_case("IDLE") {
                                current_turn_input.clear();
                                turn_reflex_fired = false;
                                if active_tools == 0 && !audio.is_playing() {
                                    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                                }
                            }
                        }
                        ServerDirective::SessionResumptionUpdate(h) => *resumption_handle = Some(h),
                        ServerDirective::GoAway(left) => {
                            let _ = ws_tx.close().await;
                            return ConnOutcome::Reconnect(left.unwrap_or_else(|| "goAway".into()));
                        }
                        ServerDirective::ToolCallCancellation(ids) => {
                            if let Ok(mut set) = cancelled_ids.lock() { set.extend(ids); }
                        }
                        ServerDirective::ToolCalls(calls) => {
                            for call in calls {
                                active_tools += 1;
                                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::ExecutingTool));
                                spawn_live_tool(
                                    call,
                                    Arc::clone(shared_ctx),
                                    Arc::clone(&reflex_cache),
                                    video_tx.clone(),
                                    tool_tx.clone(),
                                    ev_tx.clone(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn format_ws_close_frame(
    frame: Option<&tokio_tungstenite::tungstenite::protocol::CloseFrame>,
) -> String {
    match frame {
        Some(f) => {
            let code: u16 = f.code.into();
            let reason = f.reason.trim();
            if reason.is_empty() {
                format!("código {code}")
            } else {
                format!("{code}: {reason}")
            }
        }
        None => "cierre del servidor".into(),
    }
}

