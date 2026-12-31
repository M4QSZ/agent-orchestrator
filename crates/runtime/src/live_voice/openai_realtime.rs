//! OpenAI Realtime WebSocket transport for Cockpit chat and Dive In.

use std::sync::{Arc, Mutex};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest, http::HeaderValue};

use super::audio::{AudioEngine, resample_pcm16le_to_f32};
use super::protocol::{LiveToolCall, ServerDirective, build_setup_message};
use super::tools::{RecentReflexCache, spawn_live_tool};
use super::voice_reflex::{
    VoiceReflex, execute_voice_reflex, is_emergency_stop_utterance, parse_voice_reflex,
};
use super::{
    LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent, LiveVoiceMode,
    LiveVoiceState,
};
use crate::pc_overlay;

pub const DEFAULT_OPENAI_REALTIME_MODEL: &str = "gpt-realtime";

/// Resolves the OpenAI API key from config BYOK or `OPENAI_API_KEY` env var.
pub fn resolve_openai_key(cfg: &LiveVoiceConfig) -> Result<String, String> {
    let key = match cfg.openai_api_key.trim() {
        "" => std::env::var("OPENAI_API_KEY").unwrap_or_default(),
        key => return Ok(key.to_owned()),
    };
    if key.trim().is_empty() {
        return Err("Missing OpenAI API key. Set openai_api_key or OPENAI_API_KEY.".into());
    }
    Ok(key.trim().to_owned())
}

pub fn resample_16k_to_24k_pcm16(pcm: &[u8]) -> Vec<u8> {
    resample_pcm16le_to_f32(pcm, 16_000, 24_000)
        .into_iter()
        .flat_map(|sample| ((sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes())
        .collect()
}

/// Adapt the shared Live Voice declarations to JSON Schema for OpenAI and Ollama.
pub(super) fn voice_functions(dive_in_enabled: bool) -> Vec<Value> {
    let direct_cfg = LiveVoiceConfig {
        dive_in_delegate_to_agent: false,
        ..LiveVoiceConfig::default()
    };
    let mut setup = build_setup_message(&direct_cfg, dive_in_enabled, None);
    let Value::Array(mut functions) = setup["setup"]["tools"][0]["functionDeclarations"].take()
    else {
        return Vec::new();
    };
    // Only filter raw video-stream `pc_screenshot` (OpenAI Realtime WS & Ollama text lack video stream);
    // keep `pc_focus_window` and `browser_act` fully available!
    let unsupported = ["pc_screenshot"];
    functions.retain(|f| !unsupported.contains(&f["name"].as_str().unwrap_or_default()));
    for function in &mut functions {
        if let Some(obj) = function.as_object_mut() {
            obj.remove("behavior");
        }
        let params = &mut function["parameters"];
        params["type"] = json!("object");
        if let Some(props) = params["properties"].as_object_mut() {
            for field in props.values_mut() {
                if let Some(ty) = field["type"].as_str() {
                    field["type"] = json!(ty.to_ascii_lowercase());
                }
            }
        }
    }
    functions
}

pub(super) fn instructions(dive_in_enabled: bool) -> &'static str {
    if dive_in_enabled {
        "You are Cockpit Dive In. Help with desktop actions and chat in the user's language. Inspect controls before acting. Read chat naturally with read_active_chat and send messages or drafts via dispatch_to_cockpit."
    } else {
        "You are Cockpit Live Voice. Speak naturally in the user's language. Use read_active_chat to read messages or drafts in full unless asked to summarize. Send requested messages via dispatch_to_cockpit with prompt or use_draft=true. Use get_cockpit_status for workspace questions."
    }
}

pub fn build_openai_session_update(cfg: &LiveVoiceConfig, dive_in_enabled: bool) -> Value {
    let delegated_dive = dive_in_enabled && cfg.dive_in_delegate_to_agent;
    let mut tools = if delegated_dive {
        Vec::new()
    } else {
        voice_functions(dive_in_enabled)
    };
    for tool in &mut tools {
        tool["type"] = json!("function");
    }
    let turn_detection = match cfg.mode {
        LiveVoiceMode::PushToTalk if !dive_in_enabled => Value::Null,
        _ if delegated_dive && cfg.dive_in_silent => {
            json!({"type": "server_vad", "silence_duration_ms": 450, "create_response": false})
        }
        _ => json!({"type": "server_vad", "silence_duration_ms": 450}),
    };
    let modalities = if dive_in_enabled && cfg.dive_in_silent {
        json!(["text"])
    } else {
        json!(["audio", "text"])
    };
    let instr = if delegated_dive {
        "You are a silent voice transcription receiver for Cockpit Dive In. Do not chat or explain."
    } else {
        instructions(dive_in_enabled)
    };
    json!({
        "type": "session.update",
        "session": {
            "modalities": modalities,
            "instructions": instr,
            "voice": "alloy",
            "input_audio_format": "pcm16",
            "output_audio_format": "pcm16",
            "input_audio_transcription": { "model": "whisper-1" },
            "turn_detection": turn_detection,
            "tools": tools,
            "tool_choice": "auto"
        }
    })
}

pub fn parse_openai_event(raw: &str) -> Vec<ServerDirective> {
    use ServerDirective::*;
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let field = |key: &str| v[key].as_str().unwrap_or_default();
    let directive = match field("type") {
        "session.created" | "session.updated" => SetupComplete,
        "input_audio_buffer.speech_started" => Interrupted,
        "response.audio.delta" | "response.output_audio.delta" => {
            let Ok(bytes) = STANDARD.decode(field("delta")) else {
                return Vec::new();
            };
            AudioPcm24k(bytes)
        }
        "response.audio_transcript.delta" | "response.output_audio_transcript.delta" => {
            OutputTranscript(field("delta").into())
        }
        "conversation.item.input_audio_transcription.completed" => {
            InputTranscript(field("transcript").into())
        }
        "response.function_call_arguments.done" if !field("name").is_empty() => {
            ToolCalls(vec![LiveToolCall {
                id: field("call_id").into(),
                name: field("name").into(),
                args: serde_json::from_str(field("arguments")).unwrap_or_else(|_| json!({})),
            }])
        }
        // OpenAI uses the shared status directive exclusively for server errors.
        "error" => InteractionStatus(
            v["error"]["message"]
                .as_str()
                .or_else(|| v["error"].as_str())
                .unwrap_or("OpenAI Realtime error")
                .into(),
        ),
        "response.done" => TurnComplete,
        _ => return Vec::new(),
    };
    vec![directive]
}

pub(super) fn start_reflex(
    text: &str,
    cfg: &LiveVoiceConfig,
    dive_in_enabled: bool,
    cache: &RecentReflexCache,
    events: &flume::Sender<LiveVoiceEvent>,
) -> bool {
    if !dive_in_enabled {
        return false;
    }
    let reflex = if is_emergency_stop_utterance(text) {
        VoiceReflex::Abort
    } else if cfg.voice_fast_reflexes
        && !cfg.guide_only
        && !cfg.dry_run
        && let Some(reflex) = parse_voice_reflex(text)
    {
        reflex
    } else {
        return false;
    };
    cache.record(&reflex);
    let events = events.clone();
    tokio::task::spawn_blocking(move || {
        let event = match execute_voice_reflex(&reflex) {
            Ok(msg) => LiveVoiceEvent::Notice(msg),
            Err(err) => LiveVoiceEvent::Error(err),
        };
        let _ = events.send(event);
    });
    true
}

fn frame(value: Value) -> Message {
    Message::Text(value.to_string().into())
}

pub(super) async fn run_openai_realtime_session(
    mut cfg: LiveVoiceConfig,
    api_key: String,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let initial_dive = initial_ctx.pc_control_enabled;
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));
    let result = async {
        let model = match cfg.openai_model.trim() {
            "" => DEFAULT_OPENAI_REALTIME_MODEL,
            name => name,
        };
        let url = format!("wss://api.openai.com/v1/realtime?model={model}");
        let mut req = url.into_client_request()?;
        let auth = HeaderValue::from_str(&format!("Bearer {}", api_key.trim()))
            .map_err(|_| "Invalid OpenAI API key header.")?;
        req.headers_mut().insert("Authorization", auth);
        req.headers_mut().insert("OpenAI-Beta", HeaderValue::from_static("realtime=v1"));

        let (mic_tx, mic_rx) = flume::bounded(64);
        let initial_mic_on = initial_ctx.auto_open_mic || cfg.mode == LiveVoiceMode::Continuous;
        let input_only = initial_ctx.pc_control_enabled && cfg.dive_in_silent;
        if initial_ctx.pc_control_enabled {
            pc_overlay::set_dive_in_pet_hud(true);
        }
        let audio = AudioEngine::start_with_options(mic_tx, initial_mic_on, cfg.speaker_echo_guard, input_only)?;
        if input_only {
            audio.set_speaker_muted(true);
        }
        let (ws, _) = tokio_tungstenite::connect_async(req).await?;
        let (mut sink, mut stream) = ws.split();
        let mut dive_in_enabled = initial_ctx.pc_control_enabled;
        let shared_ctx = Arc::new(Mutex::new(initial_ctx));
        let reflex_cache = Arc::new(RecentReflexCache::new());
        let (tool_tx, tool_rx) = flume::unbounded::<(String, String, Value)>();
        let (video_tx, _video_rx) = flume::bounded(4);
        let mut mic_active = initial_mic_on;
        let respond = frame(json!({"type": "response.create"}));
        let mut refresh = true;
        let mut buffered = false;
        let mut partial_input = String::new();
        loop {
            if refresh {
                let update = build_openai_session_update(&cfg, dive_in_enabled);
                sink.send(frame(update)).await?;
                pc_overlay::set_voice_cursor_pulse(dive_in_enabled && mic_active);
                refresh = false;
            }
            tokio::select! {
                cmd = cmd_rx.recv_async() => match cmd {
                    Ok(LiveVoiceCommand::Stop) | Err(_) => break,
                    Ok(LiveVoiceCommand::SetMicActive(on)) => {
                        audio.set_mic_enabled(on);
                        // In Dive In, server_vad is always active so manual commit/response.create conflicts.
                        if mic_active && !on && !dive_in_enabled && cfg.mode == LiveVoiceMode::PushToTalk && buffered {
                            sink.send(frame(json!({"type": "input_audio_buffer.commit"}))).await?;
                            sink.send(respond.clone()).await?;
                            buffered = false;
                        }
                        mic_active = on;
                        pc_overlay::set_voice_cursor_pulse(dive_in_enabled && on);
                    }
                    Ok(LiveVoiceCommand::SetMode(mode)) => {
                        cfg.mode = mode;
                        mic_active = mode == LiveVoiceMode::Continuous;
                        audio.set_mic_enabled(mic_active);
                        buffered = false;
                        refresh = true;
                    }
                    Ok(LiveVoiceCommand::SetComputerControl(on)) => {
                        cfg.voice_computer_control = on;
                        if let Ok(mut ctx) = shared_ctx.lock() {
                            ctx.pc_control_enabled = on;
                        }
                        dive_in_enabled = on;
                        refresh = true;
                    }
                    Ok(LiveVoiceCommand::UpdateContext(next)) => {
                        refresh = dive_in_enabled != next.pc_control_enabled;
                        dive_in_enabled = next.pc_control_enabled;
                        if let Ok(mut ctx) = shared_ctx.lock() {
                            *ctx = *next;
                        }
                    }
                    Ok(LiveVoiceCommand::ResumePcControl) => {
                        pc_overlay::clear_pc_control_abort();
                        pc_overlay::resume_pc_control();
                    }
                    Ok(LiveVoiceCommand::SetSpeakerMuted(m)) => audio.set_speaker_muted(m),
                    Ok(LiveVoiceCommand::SetEchoGuard(g)) => audio.set_echo_guard(g),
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
                    Ok(LiveVoiceCommand::SetDiveInSilent(on)) => {
                        cfg.dive_in_silent = on;
                        if dive_in_enabled {
                            audio.set_speaker_muted(on);
                            if on {
                                audio.clear_playback();
                            }
                            refresh = true;
                        }
                    }
                    Ok(LiveVoiceCommand::SetDiveInDelegateToAgent(on)) => {
                        refresh = dive_in_enabled && cfg.dive_in_delegate_to_agent != on;
                        cfg.dive_in_delegate_to_agent = on;
                    }
                    Ok(LiveVoiceCommand::SetBlackoutApps(apps)) => super::screen_stream::set_custom_blackout_apps(apps),
                    Ok(LiveVoiceCommand::SendText(txt)) => {
                        let clean = txt.trim();
                        if dive_in_enabled && cfg.dive_in_delegate_to_agent {
                            let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(clean.to_string()));
                            if !start_reflex(clean, &cfg, dive_in_enabled, &reflex_cache, &ev_tx) {
                                let ctx_c = shared_ctx.clone();
                                let ev_c = ev_tx.clone();
                                let (guide, dry, u) = (cfg.guide_only, cfg.dry_run, clean.to_string());
                                tokio::task::spawn_blocking(move || {
                                    if let Err(err) = super::dive_router::dispatch_dive_in_command(&u, &ctx_c, guide, dry, &ev_c) {
                                        let _ = ev_c.send(LiveVoiceEvent::Notice(err));
                                    }
                                });
                            }
                        } else {
                            let create = json!({
                                "type": "conversation.item.create",
                                "item": { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": clean }] }
                            });
                            sink.send(frame(create)).await?;
                            sink.send(respond.clone()).await?;
                        }
                    }
                },
                Ok(bytes) = mic_rx.recv_async() => {
                    if mic_active {
                        let pcm = resample_16k_to_24k_pcm16(&bytes);
                        let b64 = STANDARD.encode(pcm);
                        let msg = json!({"type": "input_audio_buffer.append", "audio": b64});
                        sink.send(frame(msg)).await?;
                        buffered = true;
                    }
                }
                Ok((call_id, _, payload)) = tool_rx.recv_async() => {
                    let item = json!({
                        "type": "conversation.item.create",
                        "item": { "type": "function_call_output", "call_id": call_id, "output": payload.to_string() }
                    });
                    sink.send(frame(item)).await?;
                    sink.send(respond.clone()).await?;
                }
                ws_msg = stream.next() => {
                    let Some(msg) = ws_msg else { break };
                    let txt = match msg? {
                        Message::Text(txt) => txt,
                        Message::Close(_) => break,
                        _ => continue,
                    };
                    if let Ok(raw_v) = serde_json::from_str::<Value>(&txt)
                        && raw_v["type"].as_str() == Some("conversation.item.input_audio_transcription.delta")
                        && let Some(delta) = raw_v["delta"].as_str()
                    {
                        partial_input.push_str(delta);
                        let _ = ev_tx.send(LiveVoiceEvent::InputPartial(partial_input.trim().to_string()));
                        continue;
                    }
                    for dir in parse_openai_event(&txt) {
                        let event = match dir {
                            ServerDirective::InteractionStatus(err) => LiveVoiceEvent::Error(err),
                            ServerDirective::AudioPcm24k(b) => {
                                if dive_in_enabled && cfg.dive_in_silent {
                                    continue;
                                }
                                audio.push_pcm24k(&b);
                                LiveVoiceEvent::StateChanged(LiveVoiceState::Speaking)
                            }
                            ServerDirective::Interrupted => {
                                audio.clear_playback();
                                LiveVoiceEvent::StateChanged(LiveVoiceState::Listening)
                            }
                            ServerDirective::InputTranscript(t) => {
                                partial_input.clear();
                                let _ = ev_tx.send(LiveVoiceEvent::InputPartial(String::new()));
                                let fired = start_reflex(&t, &cfg, dive_in_enabled, &reflex_cache, &ev_tx);
                                if !fired
                                    && dive_in_enabled
                                    && cfg.dive_in_delegate_to_agent
                                    && super::dive_router::should_route_to_agent(&t)
                                {
                                    let ctx_c = shared_ctx.clone();
                                    let ev_c = ev_tx.clone();
                                    let (guide, dry, u) = (cfg.guide_only, cfg.dry_run, t.clone());
                                    tokio::task::spawn_blocking(move || {
                                        if let Err(err) = super::dive_router::dispatch_dive_in_command(&u, &ctx_c, guide, dry, &ev_c) {
                                            let _ = ev_c.send(LiveVoiceEvent::Notice(err));
                                        }
                                    });
                                }
                                LiveVoiceEvent::InputTranscript(t)
                            }
                            ServerDirective::OutputTranscript(t) => {
                                if dive_in_enabled && cfg.dive_in_silent {
                                    continue;
                                }
                                LiveVoiceEvent::OutputTranscript(t)
                            }
                            ServerDirective::ToolCalls(calls) => {
                                for call in calls {
                                    spawn_live_tool(call, shared_ctx.clone(), reflex_cache.clone(), video_tx.clone(), tool_tx.clone(), ev_tx.clone());
                                }
                                LiveVoiceEvent::StateChanged(LiveVoiceState::ExecutingTool)
                            }
                            ServerDirective::TurnComplete | ServerDirective::SetupComplete => LiveVoiceEvent::StateChanged(LiveVoiceState::Listening),
                            _ => continue,
                        };
                        let _ = ev_tx.send(event);
                    }
                }
            }
        }
        pc_overlay::set_voice_cursor_pulse(false);
        if dive_in_enabled {
            pc_overlay::notify_stop_pc_control(false);
        }
        audio.clear_playback();
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    }.await;
    pc_overlay::set_voice_cursor_pulse(false);
    if initial_dive {
        pc_overlay::set_dive_in_pet_hud(false);
        pc_overlay::notify_stop_pc_control(false);
    }
    let state = match result {
        Ok(()) => LiveVoiceState::Disconnected,
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(format!("OpenAI Realtime: {err}")));
            LiveVoiceState::Error
        }
    };
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(state));
}
