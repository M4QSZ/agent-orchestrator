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
    ServerDirective, build_audio_chunk_message, build_audio_stream_end_message,
    build_setup_message, build_tool_response_message, build_ws_url, parse_server_message,
    redact_api_key,
};
use super::tools::spawn_live_tool;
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
pub fn start_session(
    cfg: LiveVoiceConfig,
    ctx: LiveVoiceContext,
) -> Result<LiveVoiceHandle, String> {
    let (api_key, _source) = resolve_api_key(&cfg)?;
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
            rt.block_on(run_session_loop(cfg, api_key, ctx, cmd_rx, ev_tx));
        })
        .map_err(|e| format!("No se pudo iniciar el hilo de Voz en Vivo: {e}"))?;

    Ok(LiveVoiceHandle { cmd_tx, events: ev_rx })
}

async fn run_session_loop(
    mut cfg: LiveVoiceConfig,
    api_key: String,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));
    let (mic_tx, mic_rx) = flume::bounded::<Vec<u8>>(64);
    let initial_mic_on = cfg.mode == LiveVoiceMode::Continuous;
    let audio = match AudioEngine::start(mic_tx, initial_mic_on, cfg.speaker_echo_guard) {
        Ok(engine) => engine,
        Err(err) => {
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
            &api_key,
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
                    return;
                }
                let _ = ev_tx.send(LiveVoiceEvent::Notice(format!("Reconectando sesión ({reason})…")));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));
                tokio::time::sleep(Duration::from_millis(450)).await;
            }
            ConnOutcome::Fatal(err) => {
                let _ = ev_tx.send(LiveVoiceEvent::Error(redact_api_key(&err, &api_key)));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                return;
            }
        }
    }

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
    api_key: &str,
    audio: &AudioEngine,
    shared_ctx: &Arc<Mutex<LiveVoiceContext>>,
    mic_active: &mut bool,
    resumption_handle: &mut Option<String>,
    mic_rx: &flume::Receiver<Vec<u8>>,
    cmd_rx: &flume::Receiver<LiveVoiceCommand>,
    ev_tx: &flume::Sender<LiveVoiceEvent>,
) -> ConnOutcome {
    let url = build_ws_url(api_key);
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
    let cancelled_ids: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let mut setup_complete = false;
    let mut active_tools = 0usize;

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
                    Ok(LiveVoiceCommand::UpdateContext { thread_id, working_dir }) => {
                        if let Ok(mut g) = shared_ctx.lock() {
                            g.thread_id = thread_id;
                            g.working_dir = working_dir;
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
                        let r = f.map(|x| x.reason.to_string()).unwrap_or_else(|| "cierre del servidor".into());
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
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                        }
                        ServerDirective::AudioPcm24k(bytes) => {
                            audio.push_pcm24k(&bytes);
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Speaking));
                        }
                        ServerDirective::InputTranscript(txt) => { let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(txt)); }
                        ServerDirective::OutputTranscript(txt) => { let _ = ev_tx.send(LiveVoiceEvent::OutputTranscript(txt)); }
                        ServerDirective::Interrupted => {
                            audio.clear_playback();
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                        }
                        ServerDirective::TurnComplete if active_tools == 0 => {
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                        }
                        ServerDirective::TurnComplete => {}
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
                                spawn_live_tool(call, Arc::clone(shared_ctx), tool_tx.clone(), ev_tx.clone());
                            }
                        }
                    }
                }
            }
        }
    }
}

