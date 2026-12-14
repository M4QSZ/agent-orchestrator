//! Integración nativa de Google Colab GPU en Cockpit (`google-colab-cli` / `colab`).
//!
//! Perfiles bajo demanda:
//! - `llm-glm53` (Colab G4 96 GB): Project Maya + túnel SSH estricto `127.0.0.1:18100`
//!   (OpenAI `/v1` + Anthropic `/v1/messages`) registrado automáticamente en `custom-models.json`.
//! - `3d` (L4/A100/G4 efímero): `Hunyuan3D-2` / `TRELLIS` / `TripoSG` -> descarga `.glb` -> `colab stop`.
//! - `audio` (T4/L4 efímero): `Stable Audio Open` / `ACE-Step` / `AudioGen` / `Chatterbox` / `F5-TTS` / `Demucs`.
//!
//! Controles obligatorios:
//! - Auto-stop por inactividad (default 15 min) + parada forzada verificando `0.00 CU/hr`.
//! - Solo túnel loopback local (`127.0.0.1`), jamás `ngrok`/`cloudflared`.
//! - 0 GB usados en el disco local del usuario (pesos en `/content` efímero de Colab).

pub mod cli;
pub mod jobs;
pub mod llm;
pub mod types;
pub mod watchdog;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use orchestrator_core::AgentKind;

pub use cli::{
    HostPlatform, build_colab_invocation, build_colab_proxy_ssh_tunnel_command,
    build_ssh_tunnel_command, cli_install_hint_for, merge_ccu_capabilities_from_text,
    parse_colab_sessions, parse_colab_usage, probe_cli_availability,
    query_colab_usage_with_capabilities, resolve_effective_colab_bin, resolve_windows_colab_bin_in,
    validate_local_endpoint, windows_path_to_wsl, wsl_path_to_windows,
};
pub use jobs::{
    build_3d_remote_command, build_audio_remote_command, build_media_remote_command,
    plan_ephemeral_3d_commands, run_3d_job, run_audio_job, run_media_job,
};
pub use llm::{
    COLAB_SSH_KEY_PATH, build_glm53_remote_bootstrap_cmd, build_ollama_remote_bootstrap_cmd,
    build_start_g4_args, build_start_gpu_args, register_colab_llm_model, register_colab_llm_plan,
    start_llm_adaptive, start_llm_glm53, stop_session, unregister_colab_llm_models,
};
pub use types::*;
pub use watchdog::{
    check_idle_and_autostop, force_stop_all, idle_remaining_secs, should_auto_stop,
};

/// Ruta de persistencia del estado de Colab GPU (`app_data_dir()/colab_state.json`).
pub fn state_path() -> PathBuf {
    crate::skills::app_data_dir().join("colab_state.json")
}

// The app and MCP bridge share this account, so a process-local mutex is insufficient.
pub(super) fn reserve_runner() -> Result<std::fs::File, String> {
    let path = state_path().with_extension("lock");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.try_lock()
        .map_err(|_| "Ya hay una operación de Colab en curso.".to_string())?;
    Ok(file)
}

/// Carga el estado persistido del runner (sin lanzar subprocesos).
pub fn load_state() -> ColabRunnerState {
    let Ok(raw) = std::fs::read_to_string(state_path()) else {
        return ColabRunnerState::default();
    };
    parse_saved_state(&raw)
}

fn parse_saved_state(raw: &str) -> ColabRunnerState {
    let mut state: ColabRunnerState = serde_json::from_str(raw).unwrap_or_default();
    // Prior desktop versions saved the brackets printed by 'colab sessions'.
    if let Some(id) = state
        .session_id
        .as_deref()
        .and_then(|id| id.strip_prefix('['))
        .and_then(|id| id.strip_suffix(']'))
        && id.starts_with("cockpit-")
    {
        state.session_id = Some(id.to_owned());
    }
    state
}

/// Guarda el estado del runner de forma atómica.
pub fn save_state(state: &ColabRunnerState) -> Result<(), String> {
    let path = state_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    std::fs::write(&tmp, &json).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, &path).is_err() {
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

/// Marca actividad reciente para reiniciar la cuenta atrás de auto-stop.
pub fn touch_activity() {
    let mut state = load_state();
    if state.phase.is_active() {
        state.last_activity_utc = chrono::Utc::now().timestamp();
        let _ = save_state(&state);
    }
}

/// Configura el tiempo de auto-stop por inactividad (5..120 min) y lo guarda en disco.
pub fn set_idle_timeout_mins(mins: u32) -> Result<ColabRunnerState, String> {
    let mut state = load_state();
    state.idle_timeout_mins = ColabRunnerState::clamp_idle_timeout(mins);
    save_state(&state)?;
    Ok(state)
}

/// Persiste el tamaño LLM preferido (`Auto`, `Small`, `Medium`, `Large`, `Ultra`) y tier opcional.
pub fn set_preferred_llm_size(
    size: ColabLlmSize,
    tier: Option<Glm53Tier>,
) -> Result<ColabRunnerState, String> {
    let mut state = load_state();
    state.preferred_llm_size = size;
    if let Some(t) = tier {
        state.preferred_glm53_tier = t;
    }
    save_state(&state)?;
    Ok(state)
}

/// Devuelve una instantánea rápida (0 subprocesos) desde `colab_state.json` para pintar UI al instante.
pub fn cached_status_snapshot() -> ColabStatusSnapshot {
    let state = load_state();
    status_snapshot_from_state(state, false)
}

/// Consulta en vivo `colab sessions` + `colab usage` (fuera del hilo UI) y actualiza `colab_state.json`.
pub fn refresh_status_snapshot() -> ColabStatusSnapshot {
    let mut state = load_state();
    let (cli_ok, cli_mode) = probe_cli_availability();
    let mut sessions = Vec::new();
    let mut usage = state.last_usage.clone().unwrap_or_default();

    let mut checked = false;
    if cli_ok
        && let Ok(raw) = cli::run_colab_cli(&["sessions".into()])
        && let Ok(mut live) = cli::query_colab_usage_with_capabilities()
    {
        checked = true;
        sessions = parse_colab_sessions(&raw);
        live.active_sessions = live.active_sessions.max(sessions.len());
        usage = live;
        // A refresh may overlap a new job. Never replace the session ID with the
        // first assignment from the account; it could belong to a notebook.
        state = load_state();
        state.last_usage = Some(usage.clone());
        if sessions.is_empty()
            && usage.is_zero_burn()
            && matches!(state.phase, ColabStatePhase::Ready | ColabStatePhase::Error)
            && state
                .started_at_utc
                .is_none_or(|t| t < chrono::Utc::now().timestamp() - 5)
        {
            if state.model_id.is_some() {
                unregister_colab_llm_models();
            }
            state.phase = ColabStatePhase::Stopped;
            state.session_id = None;
            state.active_profile = None;
            state.model_id = None;
            state.gpu = None;
            state.tunnel_pid = None;
            state.started_at_utc = None;
        }
        let _ = save_state(&state);
    }

    let now = chrono::Utc::now().timestamp();
    let idle_rem = idle_remaining_secs(&state, now);
    let zero_burn_verified = checked && usage.is_zero_burn() && sessions.is_empty();
    ColabStatusSnapshot {
        state,
        sessions,
        usage,
        idle_remaining_secs: idle_rem,
        cli_available: cli_ok,
        cli_mode,
        cli_install_hint: cli_install_hint_for(HostPlatform::current()),
        zero_burn_verified,
    }
}

pub(crate) fn status_snapshot_from_state(
    state: ColabRunnerState,
    query_live: bool,
) -> ColabStatusSnapshot {
    if query_live {
        return refresh_status_snapshot();
    }
    let now = chrono::Utc::now().timestamp();
    let usage = state.last_usage.clone().unwrap_or_default();
    let zero_burn_verified =
        state.last_usage.is_some() && !state.phase.is_active() && usage.is_zero_burn();
    let idle_rem = idle_remaining_secs(&state, now);
    ColabStatusSnapshot {
        state,
        sessions: Vec::new(),
        usage,
        idle_remaining_secs: idle_rem,
        cli_available: false,
        cli_mode: "cached".into(),
        cli_install_hint: cli_install_hint_for(HostPlatform::current()),
        zero_burn_verified,
    }
}

/// Detecta si un identificador de modelo corresponde a un servidor LLM temporal de Google Colab.
pub fn is_colab_model_id(model_id: &str) -> bool {
    let low = model_id.trim().to_ascii_lowercase();
    low.starts_with("glm-5.3-flash-colab")
        || low.starts_with("colab-g4/")
        || low.starts_with("colab/")
        || low.starts_with("colab-small-")
        || low.starts_with("colab-medium-")
        || low.starts_with("colab-large-")
}

/// Si `model` es un modelo Colab activo, devuelve las variables de entorno loopback a inyectar
/// en el CLI correspondiente (`Claude Code` -> Anthropic `/v1/messages`, `OpenCode` -> OpenAI `/v1`)
/// y reinicia el contador de inactividad.
pub fn active_llm_env_for_model(kind: AgentKind, model: Option<&str>) -> Vec<(String, String)> {
    let Some(m) = model.filter(|m| is_colab_model_id(m)) else {
        return Vec::new();
    };
    let state = load_state();
    if state.phase != ColabStatePhase::Ready || state.model_id.as_deref() != m.rsplit('/').next() {
        return Vec::new();
    }
    let port = if state.local_port == 0 {
        DEFAULT_COLAB_LLM_PORT
    } else {
        state.local_port
    };
    let openai_url = format!("http://127.0.0.1:{port}/v1");
    let anthropic_url = format!("http://127.0.0.1:{port}");
    if validate_local_endpoint(&openai_url).is_err() {
        return Vec::new();
    }
    touch_activity();
    match kind {
        AgentKind::ClaudeCode => vec![
            ("ANTHROPIC_BASE_URL".into(), anthropic_url),
            ("ANTHROPIC_AUTH_TOKEN".into(), "sk-local".into()),
        ],
        AgentKind::OpenCode | AgentKind::CodexCli => vec![
            ("OPENAI_BASE_URL".into(), openai_url),
            ("OPENAI_API_KEY".into(), "sk-local".into()),
        ],
        AgentKind::Antigravity => Vec::new(),
    }
}

/// Guía clara y concisa para `/colab` y documentación interactiva.
pub fn format_help_markdown(snap: &ColabStatusSnapshot) -> String {
    let usage = if snap.cli_available {
        format!("{:.2} CU/hr", snap.usage.cu_per_hour)
    } else {
        "usa /colab status para verificar el consumo".into()
    };
    format!(
        "### Google Colab en Cockpit\n{} · {} · {}\n\n\
         - Consulta las sesiones y el saldo con `/colab status`.\n\
         - Inicia el modelo de código en una T4 con `/colab start small`. También puedes elegir medium, large, ultra o auto.\n\
         - Imagen 4K proporcional o fondo transparente con `/colab run media upscale foto.jpg` o `/colab run media cutout foto.jpg`.\n\
         - Subtítulos SRT con `/colab run media transcribe clip.mp4` y video H.264 con `/colab run media video clip.mp4`.\n\
         - Modelo GLB con `/colab run 3d objeto.png modelo.glb`.\n\
         - Audio con `/colab run audio stems mezcla.wav`, sfx, music o tts.\n\
         - Pon las rutas con espacios entre comillas. Los trabajos envían el archivo elegido a Colab, guardan el resultado y cierran su sesión.\n\
         - `/colab stop` cierra la sesión de Cockpit. `/colab idle 15` cambia la espera del modelo, ahora de {} min.",
        snap.state.phase.label_es(),
        usage,
        snap.usage.eligible_gpus_summary(),
        snap.state.idle_timeout_mins
    )
}
