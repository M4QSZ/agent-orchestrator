//! Local Whisper and Ollama voice sessions. Text input also works without a microphone.

use std::process::Command;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;

use super::audio::AudioEngine;
use super::openai_realtime::{instructions, start_reflex, voice_functions};
use super::protocol::LiveToolCall;
use super::tools::{RecentReflexCache, spawn_live_tool};
use super::{
    LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent, LiveVoiceMode,
    LiveVoiceState,
};
use crate::pc_overlay;

pub fn default_ollama_url() -> String {
    format!("http://{}:11434", std::net::Ipv4Addr::LOCALHOST)
}
pub const DEFAULT_OLLAMA_MODEL: &str = "qwen2.5:7b";

fn nonempty<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    match value.trim() {
        "" => fallback,
        text => text,
    }
}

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

/// Transcribe audio PCM 16 kHz local: usa TinyASR embebido por defecto (ES+EN `$0`) y
/// recurre a `whisper-cli` solo si el usuario configuró un modelo `.bin` externo o TinyASR falló.
pub fn transcribe_with_local_whisper(
    whisper_bin: &str,
    whisper_model: &str,
    pcm16_16k: &[u8],
) -> Result<String, String> {
    if pcm16_16k.len() < 3_200 {
        return Ok(String::new());
    }
    if whisper_model.trim().is_empty()
        && let Ok(text) = crate::tiny_asr::transcribe_pcm16_16k(
            pcm16_16k,
            crate::tiny_asr::TinyAsrLanguage::AutoEsEn,
            true,
        )
    {
        return Ok(text);
    }
    let bin = nonempty(whisper_bin, "whisper-cli");
    let tmp = tempfile::NamedTempFile::with_suffix(".wav").map_err(|e| e.to_string())?;
    std::fs::write(tmp.path(), encode_pcm16_16k_wav(pcm16_16k))
        .map_err(|e| format!("Failed to write temp WAV: {e}"))?;
    let mut cmd = Command::new(bin);
    cmd.arg("-f").arg(tmp.path()).args(["-nt", "-l", "auto"]);
    if !whisper_model.trim().is_empty() {
        cmd.args(["-m", whisper_model.trim()]);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("{bin} failed: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Local Whisper failed: {}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn build_ollama_chat_payload(model: &str, user_text: &str, dive_in_enabled: bool) -> Value {
    let tools: Vec<_> = voice_functions(dive_in_enabled)
        .into_iter()
        .map(|function| json!({"type": "function", "function": function}))
        .collect();
    json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role": "system", "content": instructions(dive_in_enabled)},
            {"role": "user", "content": user_text}
        ],
        "tools": tools
    })
}

async fn query_ollama(endpoint: String, body: Value) -> anyhow::Result<Value> {
    spawn_blocking(move || {
        let response = ureq::post(&endpoint)
            .timeout(std::time::Duration::from_secs(30))
            .set("Content-Type", "application/json")
            .send_string(&body.to_string())?;
        let mut json: Value = serde_json::from_str(&response.into_string()?)?;
        anyhow::ensure!(json["message"].is_object(), "Missing Ollama message");
        Ok(json["message"].take())
    })
    .await?
}

async fn ollama_turn(
    endpoint: &str,
    model: &str,
    text: String,
    ctx: &Arc<Mutex<LiveVoiceContext>>,
    cache: &Arc<RecentReflexCache>,
    events: &flume::Sender<LiveVoiceEvent>,
) -> anyhow::Result<()> {
    let _ = events.send(LiveVoiceEvent::StateChanged(LiveVoiceState::ExecutingTool));
    let (video_tx, _video_rx) = flume::bounded(1);
    let mut history = Vec::new();
    for round in 0..8 {
        let enabled = ctx.lock().is_ok_and(|g| g.pc_control_enabled);
        let mut body = build_ollama_chat_payload(model, &text, enabled);
        if let Some(messages) = body["messages"].as_array_mut() {
            messages.extend(history.iter().cloned());
        }
        let msg = query_ollama(endpoint.to_owned(), body).await?;
        let reply = msg["content"].as_str().unwrap_or_default().trim();
        if !reply.is_empty() {
            let _ = events.send(LiveVoiceEvent::OutputTranscript(reply.into()));
        }
        let Some(calls) = msg["tool_calls"].as_array().filter(|c| !c.is_empty()) else {
            return Ok(());
        };
        history.push(msg.clone());
        for (index, entry) in calls.iter().enumerate() {
            let function = &entry["function"];
            let name = function["name"]
                .as_str()
                .context("Missing Ollama tool name")?;
            let call = LiveToolCall {
                id: format!("ollama-{round}-{index}"),
                name: name.into(),
                args: function["arguments"].clone(),
            };
            let (tool_tx, tool_rx) = flume::bounded(1);
            spawn_live_tool(
                call,
                ctx.clone(),
                cache.clone(),
                video_tx.clone(),
                tool_tx,
                events.clone(),
            );
            let (_, tool, result) = tool_rx.recv_async().await?;
            history.push(json!({"role":"tool", "tool_name":tool, "content":result.to_string()}));
        }
    }
    anyhow::bail!("Ollama exceeded the tool round limit")
}

#[derive(Default)]
pub(super) struct Utterance {
    pcm: Vec<u8>,
    silence: usize,
}

impl Utterance {
    pub(super) fn push(&mut self, bytes: &[u8], mode: LiveVoiceMode) -> bool {
        const BYTES_PER_SECOND: usize = 32_000;
        if mode == LiveVoiceMode::Continuous {
            let energy: f64 = bytes
                .chunks_exact(2)
                .map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])).powi(2))
                .sum();
            let rms = (energy / (bytes.len() / 2).max(1) as f64).sqrt();
            if rms >= 500.0 {
                self.silence = 0;
            } else if self.pcm.is_empty() {
                return false;
            } else {
                self.silence += bytes.len();
            }
        }
        self.pcm.extend_from_slice(bytes);
        self.silence >= BYTES_PER_SECOND * 9 / 10 || self.pcm.len() >= BYTES_PER_SECOND * 20
    }
}

pub(super) async fn run_local_offline_session(
    mut cfg: LiveVoiceConfig,
    initial_ctx: LiveVoiceContext,
    cmd_rx: flume::Receiver<LiveVoiceCommand>,
    ev_tx: flume::Sender<LiveVoiceEvent>,
) {
    let (mic_tx, mic_rx) = flume::bounded(64);
    let initial_mic_on = initial_ctx.auto_open_mic || cfg.mode == LiveVoiceMode::Continuous;
    let initial_dive = initial_ctx.pc_control_enabled;
    if initial_dive {
        pc_overlay::set_dive_in_pet_hud(true);
    }
    let audio = match AudioEngine::start_with_options(mic_tx, initial_mic_on, cfg.speaker_echo_guard, true) {
        Ok(a) => Some(a),
        Err(err) => {
            let _ = ev_tx.send(LiveVoiceEvent::Error(format!("Micrófono no disponible: {err}")));
            let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
            if initial_dive {
                pc_overlay::set_dive_in_pet_hud(false);
            }
            return;
        }
    };
    let shared_ctx = Arc::new(Mutex::new(initial_ctx));
    let cache = Arc::new(RecentReflexCache::new());
    let mut mic_active = initial_mic_on;
    pc_overlay::set_voice_cursor_pulse(initial_dive && mic_active);
    let mut utterance = Utterance::default();
    let default_base = default_ollama_url();
    let base = nonempty(&cfg.ollama_url, &default_base);
    let endpoint = format!("{}/api/chat", base.trim_end_matches('/'));
    let model = nonempty(&cfg.ollama_model, DEFAULT_OLLAMA_MODEL);
    // One job per stage at a time. The command loop keeps polling both while the mic is live.
    let (pcm_tx, pcm_rx) = flume::bounded::<Vec<u8>>(4);
    let transcripts = pcm_rx.stream().then(|pcm| {
        let bin = cfg.whisper_bin.clone();
        let path = cfg.whisper_model.clone();
        spawn_blocking(move || transcribe_with_local_whisper(&bin, &path, &pcm))
    });
    let (turn_tx, turn_rx) = flume::bounded(8);
    let turns = turn_rx
        .stream()
        .then(|text| ollama_turn(&endpoint, model, text, &shared_ctx, &cache, &ev_tx));
    tokio::pin!(transcripts, turns);
    let ready_msg = if initial_dive && cfg.dive_in_delegate_to_agent {
        "Dive In Local ready (Whisper → Active Agent)".to_string()
    } else {
        format!("Local Offline ready (Ollama: {model})")
    };
    let _ = ev_tx.send(LiveVoiceEvent::Notice(ready_msg));
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));

    loop {
        let mut flush = false;
        let mut input = None;
        tokio::select! {
            cmd = cmd_rx.recv_async() => match cmd {
                Ok(LiveVoiceCommand::Stop) | Err(_) => break,
                Ok(LiveVoiceCommand::SetMicActive(on)) => {
                    mic_active = on;
                    if let Some(a) = &audio { a.set_mic_enabled(on); }
                    let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                    pc_overlay::set_voice_cursor_pulse(pc_ok && on);
                    flush = !on;
                }
                Ok(LiveVoiceCommand::SetMode(mode)) => {
                    cfg.mode = mode;
                    mic_active = mode == LiveVoiceMode::Continuous;
                    if let Some(a) = &audio { a.set_mic_enabled(mic_active); }
                    let pc_ok = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
                    pc_overlay::set_voice_cursor_pulse(pc_ok && mic_active);
                    flush = true;
                }
                Ok(LiveVoiceCommand::SetComputerControl(on)) => {
                    cfg.voice_computer_control = on;
                    if let Ok(mut ctx) = shared_ctx.lock() { ctx.pc_control_enabled = on; }
                    pc_overlay::set_voice_cursor_pulse(on && mic_active);
                }
                Ok(LiveVoiceCommand::UpdateContext(next)) => {
                    if let Ok(mut ctx) = shared_ctx.lock() { *ctx = *next; }
                }
                Ok(LiveVoiceCommand::ResumePcControl) => {
                    pc_overlay::clear_pc_control_abort();
                    pc_overlay::resume_pc_control();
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
                Ok(LiveVoiceCommand::SetBlackoutApps(apps)) => super::screen_stream::set_custom_blackout_apps(apps),
                Ok(LiveVoiceCommand::SetSpeakerMuted(m)) => if let Some(a) = &audio { a.set_speaker_muted(m); },
                Ok(LiveVoiceCommand::SetEchoGuard(g)) => if let Some(a) = &audio { a.set_echo_guard(g); },
                Ok(LiveVoiceCommand::SendText(txt)) => input = Some(txt),
            },
            Ok(bytes) = mic_rx.recv_async() => {
                flush = mic_active && utterance.push(&bytes, cfg.mode);
            }
            Some(result) = transcripts.next() => match result.map_err(|e| e.to_string()).and_then(|r| r) {
                Ok(text) => input = Some(text),
                Err(e) => { let _ = ev_tx.send(LiveVoiceEvent::Error(e)); }
            },
            Some(result) = turns.next() => {
                if let Err(e) = result {
                    let _ = ev_tx.send(LiveVoiceEvent::Error(format!("Ollama: {e}")));
                }
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Listening));
            }
        }
        if flush
            && !utterance.pcm.is_empty()
            && pcm_tx.try_send(std::mem::take(&mut utterance).pcm).is_err()
        {
            let _ = ev_tx.send(LiveVoiceEvent::Error("Whisper queue full".into()));
        }
        if let Some(text) = input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let _ = ev_tx.send(LiveVoiceEvent::InputTranscript(text.into()));
            let enabled = shared_ctx.lock().is_ok_and(|g| g.pc_control_enabled);
            if start_reflex(text, &cfg, enabled, &cache, &ev_tx) {
                continue;
            }
            if enabled
                && cfg.dive_in_delegate_to_agent
                && super::dive_router::should_route_to_agent(text)
            {
                let ctx_c = shared_ctx.clone();
                let ev_c = ev_tx.clone();
                let (guide, dry, u) = (cfg.guide_only, cfg.dry_run, text.to_owned());
                tokio::task::spawn_blocking(move || {
                    if let Err(err) =
                        super::dive_router::dispatch_dive_in_command(&u, &ctx_c, guide, dry, &ev_c)
                    {
                        let _ = ev_c.send(LiveVoiceEvent::Notice(err));
                    }
                });
            } else if turn_tx.try_send(text.to_owned()).is_err() {
                let _ = ev_tx.send(LiveVoiceEvent::Error("Ollama queue full".into()));
            }
        }
    }
    pc_overlay::set_voice_cursor_pulse(false);
    if initial_dive {
        pc_overlay::set_dive_in_pet_hud(false);
        pc_overlay::notify_stop_pc_control(false);
    }
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Disconnected));
}
