//! Máquina de estados de Voz en Vivo, ciclo WebSocket + reconexión `sessionResumption`
//! y ejecución asíncrona (`NON_BLOCKING`) de `dispatch_to_cockpit`.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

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
    LiveVoiceBackend, LiveVoiceCommand, LiveVoiceConfig, LiveVoiceContext, LiveVoiceEvent,
    LiveVoiceMode, LiveVoiceState, local_offline, openai_realtime, resolve_api_key,
    tiny_asr_session,
};

static RUSTLS_INIT: Once = Once::new();

mod socket;

use socket::run_single_ws;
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
    crate::pc_overlay::set_guide_only(cfg.guide_only);
    crate::pc_overlay::set_dry_run(cfg.dry_run);
    screen_stream::set_custom_blackout_apps(cfg.privacy_blackout_apps.clone());
    if ctx.pc_control_enabled {
        crate::pc_overlay::clear_pc_control_abort();
    }

    // Dive In Mode always uses local TinyASR ($0, ES+EN, silent, zero cloud API keys).
    // Conversational Live Voice never runs TinyASR and always uses a conversational voice backend.
    let is_dive_in = ctx.pc_control_enabled;
    let conv_backend = super::effective_conversational_backend(&cfg);

    let openai_key = if !is_dive_in && conv_backend == LiveVoiceBackend::OpenAiRealtime {
        Some(openai_realtime::resolve_openai_key(&cfg)?)
    } else {
        None
    };

    let (byok_key, managed_lic) = if !is_dive_in && conv_backend == LiveVoiceBackend::GeminiLive {
        let byok = resolve_api_key(&cfg).ok().map(|(k, _)| k);
        let lic = crate::license::load_license();
        let managed = if lic.can_use_managed_voice() { Some(lic) } else { None };
        if byok.is_none() && managed.is_none() {
            return Err(resolve_api_key(&cfg).unwrap_err());
        }
        (byok, managed)
    } else {
        (None, None)
    };

    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });

    let (cmd_tx, cmd_rx) = flume::unbounded::<LiveVoiceCommand>();
    let (ev_tx, ev_rx) = flume::unbounded::<LiveVoiceEvent>();

    std::thread::Builder::new()
        .name(if is_dive_in {
            "cockpit-dive-in".into()
        } else {
            "cockpit-live-voice".into()
        })
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                let _ = ev_tx.send(LiveVoiceEvent::Error("No se pudo iniciar Tokio para Live Voice.".into()));
                let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Error));
                return;
            };
            if is_dive_in {
                rt.block_on(tiny_asr_session::run_tiny_asr_session(cfg, ctx, cmd_rx, ev_tx));
                return;
            }
            match conv_backend {
                LiveVoiceBackend::GeminiLive | LiveVoiceBackend::TinyAsr => {
                    rt.block_on(run_session_loop(cfg, byok_key, managed_lic, ctx, cmd_rx, ev_tx));
                }
                LiveVoiceBackend::OpenAiRealtime => {
                    let key = openai_key.unwrap_or_default();
                    rt.block_on(openai_realtime::run_openai_realtime_session(cfg, key, ctx, cmd_rx, ev_tx));
                }
                LiveVoiceBackend::LocalOffline => {
                    rt.block_on(local_offline::run_local_offline_session(cfg, ctx, cmd_rx, ev_tx));
                }
            }
        })
        .map_err(|e| format!("No se pudo iniciar el hilo de Voz en Vivo: {e}"))?;

    Ok(LiveVoiceHandle { cmd_tx, events: ev_rx })
}

struct OverlayCleanupGuard(bool);
impl Drop for OverlayCleanupGuard {
    fn drop(&mut self) {
        crate::pc_overlay::set_voice_cursor_pulse(false);
        if self.0 {
            crate::pc_overlay::set_dive_in_pet_hud(false);
            crate::pc_overlay::notify_stop_pc_control(false);
        }
    }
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
    let initial_mic_on = initial_ctx.auto_open_mic || cfg.mode == LiveVoiceMode::Continuous;
    let initial_dive_silent = initial_ctx.pc_control_enabled && cfg.dive_in_silent;
    if initial_ctx.pc_control_enabled {
        crate::pc_overlay::set_dive_in_pet_hud(true);
    }
    let _overlay_cleanup = OverlayCleanupGuard(initial_ctx.pc_control_enabled);
    let audio = match AudioEngine::start_with_options(
        mic_tx,
        initial_mic_on,
        cfg.speaker_echo_guard,
        initial_dive_silent,
    ) {
        Ok(engine) => {
            if initial_dive_silent {
                engine.set_speaker_muted(true);
            }
            engine
        }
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
    audio.clear_playback();
    let _ = ev_tx.send(LiveVoiceEvent::StateChanged(LiveVoiceState::Disconnected));
}

enum ConnOutcome {
    Stopped,
    Reconnect(String),
    Fatal(String),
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
