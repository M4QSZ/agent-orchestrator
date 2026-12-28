//! OpenAI Realtime WebSocket backend for Dive In Mode (`wss://api.openai.com/v1/realtime`).
//!
//! Brings OpenDive / Opensky multi-backend parity into native Rust: streams 24 kHz PCM16 audio
//! bidirectionally, supports bilingual EN/ES Dive In desktop tools, `<10ms` local voice reflexes,
//! server VAD barge-in, and text injection over the same `LiveVoiceHandle` interface.

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

use super::audio::AudioEngine;
use super::protocol::{LiveToolCall, ServerDirective};
use super::tools::{RecentReflexCache, spawn_live_tool};
use super::voice_reflex::{execute_voice_reflex, parse_voice_reflex};
use super::{
    LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent, LiveVoiceMode,
    LiveVoiceState,
};

pub const DEFAULT_OPENAI_REALTIME_MODEL: &str = "gpt-realtime";

/// Resolves the OpenAI API key from config BYOK or `OPENAI_API_KEY` env var.
pub fn resolve_openai_key(cfg: &LiveVoiceConfig) -> Result<String, String> {
    let local = cfg.openai_api_key.trim();
    if !local.is_empty() {
        return Ok(local.to_string());
    }
    if let Ok(env_key) = std::env::var("OPENAI_API_KEY")
        && !env_key.trim().is_empty()
    {
        return Ok(env_key.trim().to_string());
    }
    Err("Missing OpenAI API key. Set `openai_api_key` in Dive In settings or `OPENAI_API_KEY`.".into())
}

/// Upsamples 16 kHz mono PCM16 LE to 24 kHz mono PCM16 LE (linear interpolation) for OpenAI Realtime.
pub fn resample_16k_to_24k_pcm16(pcm16_16k: &[u8]) -> Vec<u8> {
    let samples: Vec<i16> = pcm16_16k
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect();
    if samples.is_empty() {
        return Vec::new();
    }
    let out_len = (samples.len() * 3) / 2;
    let mut out = Vec::with_capacity(out_len * 2);
    for i in 0..out_len {
        let pos = (i as f32) * (2.0 / 3.0);
        let idx = (pos.floor() as usize).min(samples.len() - 1);
        let next = (idx + 1).min(samples.len() - 1);
        let frac = pos - (idx as f32);
        let val = (samples[idx] as f32) * (1.0 - frac) + (samples[next] as f32) * frac;
        out.extend_from_slice(&(val.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Builds the OpenAI Realtime `session.update` payload with bilingual Dive In tools.
pub fn build_openai_session_update(cfg: &LiveVoiceConfig) -> Value {
    let mut tools = vec![
        json!({
            "type": "function",
            "name": "dispatch_to_cockpit",
            "description": "Dispatch a coding, debugging, or multi-file task to Cockpit's local agent.",
            "parameters": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "project": { "type": "string" },
                    "new_chat": { "type": "boolean" }
                },
                "required": ["prompt"]
            }
        }),
        json!({
            "type": "function",
            "name": "get_cockpit_status",
            "description": "Inspect active Cockpit project and recent chats.",
            "parameters": { "type": "object", "properties": {} }
        }),
    ];
    if cfg.voice_computer_control {
        tools.extend([
            json!({
                "type": "function",
                "name": "pc_inspect_screen",
                "description": "Read active desktop windows and UIA/AX/OCR controls (#1, #2...) at 0 vision tokens.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "window": { "type": "string" },
                        "max_nodes": { "type": "integer" }
                    }
                }
            }),
            json!({
                "type": "function",
                "name": "pc_act",
                "description": "Act on a UI element by '#id' or label (click, double_click, right_click, hover, type, clear_and_type, scroll).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string" },
                        "action": { "type": "string" },
                        "text": { "type": "string" },
                        "window": { "type": "string" }
                    },
                    "required": ["target"]
                }
            }),
            json!({
                "type": "function",
                "name": "pc_keyboard",
                "description": "Type text or press a hotkey combo (e.g. 'ctrl+c', 'enter').",
                "parameters": {
                    "type": "object",
                    "properties": { "text": { "type": "string" }, "keys": { "type": "string" } }
                }
            }),
            json!({
                "type": "function",
                "name": "pc_mouse",
                "description": "Move, click, or scroll at screen coordinates (x, y).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string" },
                        "x": { "type": "integer" },
                        "y": { "type": "integer" },
                        "scroll_delta": { "type": "integer" }
                    },
                    "required": ["action", "x", "y"]
                }
            }),
            json!({
                "type": "function",
                "name": "pc_launch_app",
                "description": "Open an application, file, or URL.",
                "parameters": {
                    "type": "object",
                    "properties": { "target": { "type": "string" } },
                    "required": ["target"]
                }
            }),
            json!({
                "type": "function",
                "name": "pc_annotate",
                "description": "Highlight a UI control or screen area in Guide Mode without clicking.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "target": { "type": "string" },
                        "label": { "type": "string" },
                        "x": { "type": "integer" },
                        "y": { "type": "integer" }
                    }
                }
            }),
            json!({
                "type": "function",
                "name": "pc_stop",
                "description": "Immediately stop Dive In Mode and hide overlay.",
                "parameters": { "type": "object", "properties": {} }
            }),
        ]);
    }

    json!({
        "type": "session.update",
        "session": {
            "modalities": ["audio", "text"],
            "instructions": "You are Cockpit Dive In Mode, an ultra-fast bilingual (English & Spanish) desktop co-pilot. Match the user's language (EN/ES). Keep voice replies under 2 short sentences. Prefer `pc_inspect_screen` + `pc_act` before raw coordinates.",
            "voice": "alloy",
            "input_audio_format": "pcm16",
            "output_audio_format": "pcm16",
            "input_audio_transcription": { "model": "whisper-1" },
            "turn_detection": { "type": "server_vad", "silence_duration_ms": 450 },
            "tools": tools,
            "tool_choice": "auto"
        }
    })
}

/// Parses an incoming OpenAI Realtime JSON event into Cockpit's unified `ServerDirective`s.
pub fn parse_openai_event(raw: &str) -> Vec<ServerDirective> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    let mut out = Vec::new();
    match kind {
        "session.created" | "session.updated" => out.push(ServerDirective::SetupComplete),
        "input_audio_buffer.speech_started" => out.push(ServerDirective::Interrupted),
        "response.audio.delta" => {
            if let Some(b64) = v.get("delta").and_then(Value::as_str)
                && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64)
            {
                out.push(ServerDirective::AudioPcm24k(bytes));
            }
        }
        "response.audio_transcript.delta" => {
            if let Some(d) = v.get("delta").and_then(Value::as_str) {
                out.push(ServerDirective::OutputTranscript(d.to_string()));
            }
        }
        "conversation.item.input_audio_transcription.completed" => {
            if let Some(t) = v.get("transcript").and_then(Value::as_str) {
                out.push(ServerDirective::InputTranscript(t.to_string()));
            }
        }
        "response.function_call_arguments.done" => {
            let id = v.get("call_id").and_then(Value::as_str).unwrap_or("").to_string();
            let name = v.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let args = v
                .get("arguments")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or_else(|| json!({}));
            if !name.is_empty() {
                out.push(ServerDirective::ToolCalls(vec![LiveToolCall { id, name, args }]));
            }
        }
        "response.done" => out.push(ServerDirective::TurnComplete),
        _ => {}
    }
    out
}

pub(super) async fn run_openai_realtime_session(
    mut cfg: LiveVoiceConfig,
    api_key: String,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Connecting));
    let model = if cfg.openai_model.trim().is_empty() {
        DEFAULT_OPENAI_REALTIME_MODEL
    } else {
        cfg.openai_model.trim()
    };
    let url = format!("wss://api.openai.com/v1/realtime?model={model}");
    let Ok(mut req) = url.into_client_request() else {
        let _ = ev_tx.send(LiveVoiceEvent::Error("Invalid OpenAI Realtime URL.".into()));
        let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
        return;
    };
    let Ok(auth_hdr) = HeaderValue::from_str(&format!("Bearer {}", api_key.trim())) else {
        let _ = ev_tx.send(LiveVoiceEvent::Error("Invalid OpenAI API key header.".into()));
        let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
        return;
    };
    req.headers_mut().insert("Authorization", auth_hdr);
    req.headers_mut().insert("OpenAI-Beta", HeaderValue::from_static("realtime=v1"));

    let (mic_tx, mic_rx) = flume::bounded::<Vec<u8>>(64);
    let initial_mic_on = cfg.mode == LiveVoiceMode::Continuous;
    let audio = match AudioEngine::start(mic_tx, initial_mic_on, cfg.speaker_echo_guard) {
        Ok(e) => e,
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(err));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            return;
        }
    };
    let ws = match tokio_tungstenite::connect_async(req).await {
        Ok((s, _)) => s,
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(format!("OpenAI Realtime WS error: {err}")));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            return;
        }
    };
    let (mut sink, mut stream) = ws.split();
    let _ = sink.send(Message::Text(build_openai_session_update(&cfg).to_string().into())).await;
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));

    let shared_ctx = Arc::new(Mutex::new(initial_ctx));
    let reflex_cache = Arc::new(RecentReflexCache::new());
    let (tool_tx, tool_rx) = flume::unbounded::<(String, String, Value)>();
    let (video_tx, _video_rx) = flume::bounded::<Vec<u8>>(4);
    let mut mic_active = initial_mic_on;

    loop {
        tokio::select! {
            cmd = cmd_rx.recv_async() => match cmd {
                Ok(LiveVoiceCommand::Stop) | Err(_) => break,
                Ok(LiveVoiceCommand::SetMicActive(on)) => {
                    mic_active = on;
                    audio.set_mic_enabled(on);
                    if !on {
                        let _ = sink.send(Message::Text(json!({"type": "input_audio_buffer.commit"}).to_string().into())).await;
                    }
                }
                Ok(LiveVoiceCommand::SetSpeakerMuted(m)) => audio.set_speaker_muted(m),
                Ok(LiveVoiceCommand::SetMode(mode)) => {
                    cfg.mode = mode;
                    mic_active = mode == LiveVoiceMode::Continuous;
                    audio.set_mic_enabled(mic_active);
                }
                Ok(LiveVoiceCommand::SetEchoGuard(g)) => { cfg.speaker_echo_guard = g; audio.set_echo_guard(g); }
                Ok(LiveVoiceCommand::SetComputerControl(on)) => cfg.voice_computer_control = on,
                Ok(LiveVoiceCommand::SetScreenVision(on)) => cfg.screen_vision_enabled = on,
                Ok(LiveVoiceCommand::SetGuideOnly(on)) => { cfg.guide_only = on; crate::pc_overlay::set_guide_only(on); }
                Ok(LiveVoiceCommand::SetDryRun(on)) => { cfg.dry_run = on; crate::pc_overlay::set_dry_run(on); }
                Ok(LiveVoiceCommand::SetBlackoutApps(apps)) => {
                    cfg.privacy_blackout_apps = apps.clone();
                    super::screen_stream::set_custom_blackout_apps(apps);
                }
                Ok(LiveVoiceCommand::SendText(txt)) => {
                    let create = json!({
                        "type": "conversation.item.create",
                        "item": { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": txt.trim() }] }
                    });
                    let _ = sink.send(Message::Text(create.to_string().into())).await;
                    let _ = sink.send(Message::Text(json!({"type": "response.create"}).to_string().into())).await;
                }
                Ok(LiveVoiceCommand::UpdateContext { thread_id, working_dir, pc_control_enabled }) => {
                    if let Ok(mut g) = shared_ctx.lock() {
                        g.thread_id = thread_id;
                        g.working_dir = working_dir;
                        g.pc_control_enabled = pc_control_enabled;
                    }
                }
            },
            pcm = mic_rx.recv_async() => {
                if let Ok(bytes) = pcm && mic_active {
                    let pcm24 = resample_16k_to_24k_pcm16(&bytes);
                    let b64 = base64::engine::general_purpose::STANDARD.encode(pcm24);
                    let msg = json!({ "type": "input_audio_buffer.append", "audio": b64 });
                    if sink.send(Message::Text(msg.to_string().into())).await.is_err() { break; }
                }
            }
            tool_res = tool_rx.recv_async() => {
                if let Ok((call_id, _name, payload)) = tool_res {
                    let item = json!({
                        "type": "conversation.item.create",
                        "item": { "type": "function_call_output", "call_id": call_id, "output": payload.to_string() }
                    });
                    let _ = sink.send(Message::Text(item.to_string().into())).await;
                    let _ = sink.send(Message::Text(json!({"type": "response.create"}).to_string().into())).await;
                }
            }
            ws_msg = stream.next() => match ws_msg {
                Some(Ok(Message::Text(txt))) => {
                    for dir in parse_openai_event(&txt) {
                        match dir {
                            ServerDirective::AudioPcm24k(b) => {
                                audio.push_pcm24k(&b);
                                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Speaking));
                            }
                            ServerDirective::Interrupted => {
                                audio.clear_playback();
                                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
                            }
                            ServerDirective::InputTranscript(t) => {
                                let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(t.clone()));
                                if cfg.voice_fast_reflexes && cfg.voice_computer_control && !cfg.guide_only
                                    && let Some(reflex) = parse_voice_reflex(&t)
                                {
                                    reflex_cache.record(&reflex);
                                    if let Ok(msg) = execute_voice_reflex(&reflex) {
                                        let _ = ev_tx.send(LiveVoiceEvent::Notice(format!("⚡ {msg}")));
                                    }
                                }
                            }
                            ServerDirective::OutputTranscript(t) => { let _ = ev_tx.send(LiveVoiceEvent::OutputTranscript(t)); }
                            ServerDirective::ToolCalls(calls) => {
                                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::ExecutingTool));
                                for call in calls {
                                    spawn_live_tool(call, shared_ctx.clone(), reflex_cache.clone(), video_tx.clone(), tool_tx.clone(), ev_tx.clone());
                                }
                            }
                            ServerDirective::TurnComplete => { let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening)); }
                            _ => {}
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Err(err)) => {
                    let _ = ev_tx.send(LiveVoiceEvent::Error(format!("OpenAI Realtime closed: {err}")));
                    break;
                }
                _ => {}
            }
        }
    }
    audio.clear_playback();
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Disconnected));
}
