use super::*;

use std::sync::atomic::{AtomicBool, Ordering};

use futures_util::{SinkExt, StreamExt};

/// RAII guard so `vision_capture_in_flight` ALWAYS clears even if capture returns `Ok(None)` or fails.
struct InFlightGuard(Arc<AtomicBool>);
impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_single_ws(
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

    let dive_in_at_setup = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
    let setup_msg = build_setup_message(cfg, dive_in_at_setup, resumption_handle.as_deref());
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
    let mut pending_reflex_deadline: Option<tokio::time::Instant> = None;
    let mut vision_tick = tokio::time::interval(Duration::from_millis(2200));
    vision_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let vision_capture_in_flight = Arc::new(AtomicBool::new(false));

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
                        let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                        crate::pc_overlay::set_voice_cursor_pulse(on && pc_ok);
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
                    Ok(LiveVoiceCommand::SetFastReflexes(on)) => {
                        cfg.voice_fast_reflexes = on;
                        if !on {
                            pending_reflex_deadline = None;
                        }
                    }
                    Ok(LiveVoiceCommand::SetScreenVision(on)) => {
                        cfg.screen_vision_enabled = on;
                        let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                        if on && setup_complete && pc_ok && !vision_capture_in_flight.swap(true, Ordering::AcqRel) {
                            let vtx = video_tx.clone();
                            let flag = Arc::clone(&vision_capture_in_flight);
                            tokio::task::spawn_blocking(move || {
                                let _guard = InFlightGuard(flag);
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
                    Ok(LiveVoiceCommand::SetDryRun(on)) => {
                        cfg.dry_run = on;
                        crate::pc_overlay::set_dry_run(on);
                    }
                    Ok(LiveVoiceCommand::SetBlackoutApps(apps)) => {
                        cfg.privacy_blackout_apps = apps.clone();
                        screen_stream::set_custom_blackout_apps(apps);
                    }
                    Ok(LiveVoiceCommand::ResumePcControl) => {
                        crate::pc_overlay::clear_pc_control_abort();
                        crate::pc_overlay::resume_pc_control();
                        let _ = ev_tx.send(LiveVoiceEvent::Notice("Dive In resumed.".into()));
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
                    Ok(LiveVoiceCommand::UpdateContext(next_ctx)) => {
                        if let Ok(mut g) = shared_ctx.lock() {
                            *g = *next_ctx;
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
            _ = vision_tick.tick(), if setup_complete && cfg.screen_vision_enabled && dive_in_at_setup => {
                let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                if pc_ok && !vision_capture_in_flight.swap(true, Ordering::AcqRel) {
                    let vtx = video_tx.clone();
                    let flag = Arc::clone(&vision_capture_in_flight);
                    tokio::task::spawn_blocking(move || {
                        let _guard = InFlightGuard(flag);
                        if let Ok(Some(jpeg)) = screen_stream::capture_adaptive_live_frame(false) {
                            let _ = vtx.try_send(jpeg);
                        }
                    });
                }
            }
            _ = async {
                if let Some(dl) = pending_reflex_deadline {
                    tokio::time::sleep_until(dl).await;
                } else {
                    std::future::pending::<()>().await;
                }
            }, if pending_reflex_deadline.is_some() => {
                pending_reflex_deadline = None;
                let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                if !turn_reflex_fired
                    && cfg.voice_fast_reflexes
                    && pc_ok
                    && !cfg.guide_only
                    && !cfg.dry_run
                    && let Some(reflex) =
                        crate::live_voice::voice_reflex::parse_voice_reflex(&current_turn_input)
                {
                    turn_reflex_fired = true;
                    reflex_cache.record(&reflex);
                    let ev_tx_clone = ev_tx.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Ok(msg) =
                            crate::live_voice::voice_reflex::execute_voice_reflex(&reflex)
                        {
                            let _ = ev_tx_clone.send(LiveVoiceEvent::ToolDispatched {
                                tool: "voice_reflex".into(),
                                summary: msg,
                            });
                        }
                    });
                }
            }
            jpeg = video_rx.recv_async(), if setup_complete => {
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
                            let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                            crate::pc_overlay::set_voice_cursor_pulse(*mic_active && pc_ok);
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
                            let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                            if cfg.voice_fast_reflexes && pc_ok {
                                if crate::live_voice::voice_reflex::is_emergency_stop_utterance(&current_turn_input)
                                    && crate::pc_overlay::load_state().active
                                {
                                    crate::pc_overlay::abort_pc_control("Voz en Vivo: detener");
                                    turn_reflex_fired = true;
                                    pending_reflex_deadline = None;
                                    let _ = ev_tx.send(LiveVoiceEvent::Notice(
                                        "Emergency voice stop triggered.".into(),
                                    ));
                                } else if !turn_reflex_fired && !cfg.guide_only && !cfg.dry_run {
                                    // Debounce 350ms so partial speech chunks never hijack a longer phrase.
                                    pending_reflex_deadline = Some(
                                        tokio::time::Instant::now() + Duration::from_millis(350),
                                    );
                                }
                            }
                            let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(txt));
                        }
                        ServerDirective::OutputTranscript(txt) => {
                            current_turn_input.clear();
                            turn_reflex_fired = false;
                            pending_reflex_deadline = None;
                            let _ = ev_tx.send(LiveVoiceEvent::OutputTranscript(txt));
                        }
                        ServerDirective::Interrupted => {
                            audio.clear_playback();
                            current_turn_input.clear();
                            turn_reflex_fired = false;
                            pending_reflex_deadline = None;
                            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                        }
                        ServerDirective::TurnComplete => {
                            current_turn_input.clear();
                            turn_reflex_fired = false;
                            pending_reflex_deadline = None;
                            if active_tools == 0 {
                                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                            }
                        }
                        ServerDirective::InteractionStatus(status) => {
                            if status.eq_ignore_ascii_case("IDLE") {
                                current_turn_input.clear();
                                turn_reflex_fired = false;
                                pending_reflex_deadline = None;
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
                            pending_reflex_deadline = None;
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
