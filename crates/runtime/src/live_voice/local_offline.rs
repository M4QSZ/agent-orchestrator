//! 100% Local Offline `$0` Dive In backend (inspired by Opensky & OpenDive).
//!
//! Pipeline: `cpal` 16 kHz mic buffer -> local `whisper-cli` (whisper.cpp) STT ->
//! `<10ms` deterministic EN/ES `voice_reflex` -> local Ollama `/api/chat` with Dive In tools.
//! Works with zero cloud API keys; also accepts direct `SendText` even if Whisper is absent.

use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::audio::AudioEngine;
use super::protocol::LiveToolCall;
use super::tools::{RecentReflexCache, spawn_live_tool};
use super::voice_reflex::{execute_voice_reflex, parse_voice_reflex};
use super::{
    LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent, LiveVoiceMode,
    LiveVoiceState,
};

pub fn default_ollama_url() -> String {
    format!("http://{}:11434", std::net::Ipv4Addr::LOCALHOST)
}
pub const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5:7b";

/// Encodes raw 16 kHz mono 16-bit signed LE PCM samples into a standard 44-byte RIFF/WAV file.
pub fn encode_pcm16_16k_wav(pcm: &[u8]) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let riff_len = 36u32.saturating_add(data_len);
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&16000u32.to_le_bytes()); // sample rate
    wav.extend_from_slice(&32000u32.to_le_bytes()); // byte rate (16000 * 2)
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

/// Runs local `whisper-cli` (whisper.cpp) on a temporary 16 kHz WAV file with zero console flash.
pub fn transcribe_with_local_whisper(
    whisper_bin: &str,
    whisper_model: &str,
    pcm16_16k: &[u8],
) -> Result<String, String> {
    if pcm16_16k.len() < 3_200 {
        return Ok(String::new());
    }
    let bin = if whisper_bin.trim().is_empty() {
        "whisper-cli"
    } else {
        whisper_bin.trim()
    };
    let tmp = std::env::temp_dir().join(format!(
        "cockpit_whisper_{}_{}.wav",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    std::fs::write(&tmp, encode_pcm16_16k_wav(pcm16_16k))
        .map_err(|e| format!("Failed to write temp WAV: {e}"))?;

    let mut cmd = Command::new(bin);
    cmd.args(["-f", &tmp.to_string_lossy(), "-nt", "-l", "auto"]);
    if !whisper_model.trim().is_empty() {
        cmd.args(["-m", whisper_model.trim()]);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output();
    let _ = std::fs::remove_file(&tmp);

    let out = out.map_err(|e| {
        format!("Local Whisper (`{bin}`) not found or failed: {e}. Install whisper.cpp or use text input.")
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Local Whisper failed: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Builds an Ollama `/api/chat` request with Dive In desktop tools.
pub fn build_ollama_chat_payload(model: &str, user_text: &str) -> Value {
    json!({
        "model": model,
        "stream": false,
        "messages": [
            {
                "role": "system",
                "content": "You are Cockpit Dive In Mode (local offline). Reply concisely in the user's language (English or Spanish). Call desktop tools when the user asks to inspect, click, type, or open apps."
            },
            { "role": "user", "content": user_text }
        ],
        "tools": [
            {
                "type": "function",
                "function": {
                    "name": "pc_inspect_screen",
                    "description": "Read active windows and UIA/OCR controls (#1, #2...).",
                    "parameters": { "type": "object", "properties": { "window": { "type": "string" } } }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "pc_act",
                    "description": "Click/type on a UI element by '#id' or name.",
                    "parameters": {
                        "type": "object",
                        "properties": { "target": { "type": "string" }, "action": { "type": "string" }, "text": { "type": "string" } },
                        "required": ["target"]
                    }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "pc_launch_app",
                    "description": "Open an app or URL.",
                    "parameters": { "type": "object", "properties": { "target": { "type": "string" } }, "required": ["target"] }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "pc_keyboard",
                    "description": "Type text or press hotkeys.",
                    "parameters": { "type": "object", "properties": { "text": { "type": "string" }, "keys": { "type": "string" } } }
                }
            },
            {
                "type": "function",
                "function": {
                    "name": "dispatch_to_cockpit",
                    "description": "Send a coding task to Cockpit.",
                    "parameters": { "type": "object", "properties": { "prompt": { "type": "string" } }, "required": ["prompt"] }
                }
            }
        ]
    })
}

fn query_ollama(url: &str, model: &str, text: &str) -> Result<(String, Vec<LiveToolCall>), String> {
    let default_base = default_ollama_url();
    let base = if url.trim().is_empty() { default_base.as_str() } else { url.trim() };
    let mdl = if model.trim().is_empty() { DEFAULT_OLLAMA_MODEL } else { model.trim() };
    let endpoint = format!("{}/api/chat", base.trim_end_matches('/'));
    let body = build_ollama_chat_payload(mdl, text);

    let resp = ureq::post(&endpoint)
        .timeout(Duration::from_secs(30))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| format!("Ollama request failed ({endpoint}): {e}"))?;
    let raw = resp.into_string().map_err(|e| format!("Ollama read failed: {e}"))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid Ollama JSON: {e}"))?;
    let msg = val.get("message").cloned().unwrap_or(Value::Null);
    let reply = msg.get("content").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let mut calls = Vec::new();
    if let Some(arr) = msg.get("tool_calls").and_then(Value::as_array) {
        for (idx, tc) in arr.iter().enumerate() {
            if let Some(func) = tc.get("function")
                && let Some(name) = func.get("name").and_then(Value::as_str)
            {
                let args = func.get("arguments").cloned().unwrap_or_else(|| json!({}));
                calls.push(LiveToolCall {
                    id: format!("ollama-{idx}"),
                    name: name.to_string(),
                    args,
                });
            }
        }
    }
    Ok((reply, calls))
}

pub(super) async fn run_local_offline_session(
    mut cfg: LiveVoiceConfig,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let (mic_tx, mic_rx) = flume::bounded::<Vec<u8>>(64);
    let initial_mic_on = cfg.mode == LiveVoiceMode::Continuous;
    let audio = AudioEngine::start(mic_tx, initial_mic_on, cfg.speaker_echo_guard).ok();
    let shared_ctx = Arc::new(Mutex::new(initial_ctx));
    let reflex_cache = Arc::new(RecentReflexCache::new());
    let (tool_tx, _tool_rx) = flume::unbounded::<(String, String, Value)>();
    let (video_tx, _video_rx) = flume::bounded::<Vec<u8>>(4);
    let mut mic_buf: Vec<u8> = Vec::new();
    let mut mic_active = initial_mic_on;

    let _ = ev_tx.send(LiveVoiceEvent::Notice(format!(
        "Local Offline Dive In ready (Ollama: {})",
        if cfg.ollama_model.trim().is_empty() { DEFAULT_OLLAMA_MODEL } else { cfg.ollama_model.trim() }
    )));
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));

    let handle_utterance = |text: String,
                            cfg: &LiveVoiceConfig,
                            shared_ctx: &Arc<Mutex<LiveVoiceContext>>,
                            reflex_cache: &Arc<RecentReflexCache>,
                            video_tx: &flume::Sender<Vec<u8>>,
                            tool_tx: &flume::Sender<(String, String, Value)>,
                            ev_tx: &flume::Sender<LiveVoiceEvent>| {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(trimmed.clone()));
        if cfg.voice_fast_reflexes && cfg.voice_computer_control && !cfg.guide_only
            && let Some(reflex) = parse_voice_reflex(&trimmed)
        {
            reflex_cache.record(&reflex);
            match execute_voice_reflex(&reflex) {
                Ok(msg) => { let _ = ev_tx.send(LiveVoiceEvent::Notice(format!("⚡ {msg}"))); }
                Err(e) => { let _ = ev_tx.send(LiveVoiceEvent::Error(e)); }
            }
            return;
        }
        let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::ExecutingTool));
        match query_ollama(&cfg.ollama_url, &cfg.ollama_model, &trimmed) {
            Ok((reply, calls)) => {
                if !reply.is_empty() {
                    let _ = ev_tx.send(LiveVoiceEvent::OutputTranscript(reply));
                }
                for call in calls {
                    spawn_live_tool(call, shared_ctx.clone(), reflex_cache.clone(), video_tx.clone(), tool_tx.clone(), ev_tx.clone());
                }
            }
            Err(e) => { let _ = ev_tx.send(LiveVoiceEvent::Error(e)); }
        }
        let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
    };

    loop {
        tokio::select! {
            cmd = cmd_rx.recv_async() => match cmd {
                Ok(LiveVoiceCommand::Stop) | Err(_) => break,
                Ok(LiveVoiceCommand::SetMicActive(on)) => {
                    mic_active = on;
                    if let Some(ref a) = audio { a.set_mic_enabled(on); }
                    if !on && !mic_buf.is_empty() {
                        let pcm = std::mem::take(&mut mic_buf);
                        match transcribe_with_local_whisper(&cfg.whisper_bin, &cfg.whisper_model, &pcm) {
                            Ok(txt) => handle_utterance(txt, &cfg, &shared_ctx, &reflex_cache, &video_tx, &tool_tx, &ev_tx),
                            Err(e) => { let _ = ev_tx.send(LiveVoiceEvent::Error(e)); }
                        }
                    }
                }
                Ok(LiveVoiceCommand::SendText(txt)) => {
                    handle_utterance(txt, &cfg, &shared_ctx, &reflex_cache, &video_tx, &tool_tx, &ev_tx);
                }
                Ok(LiveVoiceCommand::SetMode(m)) => { cfg.mode = m; mic_active = m == LiveVoiceMode::Continuous; }
                Ok(LiveVoiceCommand::SetComputerControl(on)) => cfg.voice_computer_control = on,
                Ok(LiveVoiceCommand::SetScreenVision(on)) => cfg.screen_vision_enabled = on,
                Ok(LiveVoiceCommand::SetGuideOnly(on)) => { cfg.guide_only = on; crate::pc_overlay::set_guide_only(on); }
                Ok(LiveVoiceCommand::SetDryRun(on)) => { cfg.dry_run = on; crate::pc_overlay::set_dry_run(on); }
                Ok(LiveVoiceCommand::SetBlackoutApps(apps)) => {
                    cfg.privacy_blackout_apps = apps.clone();
                    super::screen_stream::set_custom_blackout_apps(apps);
                }
                Ok(LiveVoiceCommand::UpdateContext { thread_id, working_dir, pc_control_enabled }) => {
                    if let Ok(mut g) = shared_ctx.lock() {
                        g.thread_id = thread_id;
                        g.working_dir = working_dir;
                        g.pc_control_enabled = pc_control_enabled;
                    }
                }
                Ok(LiveVoiceCommand::SetSpeakerMuted(_)) | Ok(LiveVoiceCommand::SetEchoGuard(_)) => {}
            },
            pcm = mic_rx.recv_async() => {
                if let Ok(bytes) = pcm && mic_active && mic_buf.len() < 16000 * 2 * 20 {
                    mic_buf.extend_from_slice(&bytes);
                }
            }
        }
    }
    let _ = PathBuf::new();
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Disconnected));
}
