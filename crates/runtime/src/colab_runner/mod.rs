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
    build_3d_remote_command, build_audio_remote_command, plan_ephemeral_3d_commands, run_3d_job,
    run_audio_job,
};
pub use llm::{
    COLAB_SSH_KEY_PATH, build_glm53_remote_bootstrap_cmd, build_ollama_remote_bootstrap_cmd,
    build_start_g4_args, build_start_gpu_args, register_colab_llm_model, register_colab_llm_plan,
    start_llm_adaptive, start_llm_glm53, stop_session, unregister_colab_llm_models,
};
pub use types::*;
pub use watchdog::{check_idle_and_autostop, force_stop_all, idle_remaining_secs, should_auto_stop};

/// Ruta de persistencia del estado de Colab GPU (`app_data_dir()/colab_state.json`).
pub fn state_path() -> PathBuf {
    crate::skills::app_data_dir().join("colab_state.json")
}

/// Carga el estado persistido del runner (sin lanzar subprocesos).
pub fn load_state() -> ColabRunnerState {
    let Ok(raw) = std::fs::read_to_string(state_path()) else {
        return ColabRunnerState::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Guarda el estado del runner de forma atómica.
pub fn save_state(state: &ColabRunnerState) -> Result<(), String> {
    let path = state_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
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

    if cli_ok {
        if let Ok(raw_s) = cli::run_colab_cli(&["sessions".into()]) {
            sessions = parse_colab_sessions(&raw_s);
        }
        if let Ok(mut live_u) = cli::query_colab_usage_with_capabilities() {
            if !sessions.is_empty() && live_u.active_sessions == 0 {
                live_u.active_sessions = sessions.len();
            }
            usage = live_u;
            state.last_usage = Some(usage.clone());
        }
        if sessions.is_empty() && usage.is_zero_burn() && state.phase == ColabStatePhase::Ready {
            // La VM se apagó externamente: reflejarlo limpiamente y limpiar modelos temporales.
            state.phase = ColabStatePhase::Stopped;
            state.session_id = None;
            state.active_profile = None;
            state.model_id = None;
            unregister_colab_llm_models();
        } else if let Some(first) = sessions.first() {
            state.session_id = Some(first.id.clone());
            if state.gpu.is_none() {
                state.gpu = Some(first.gpu.clone());
            }
            if matches!(state.phase, ColabStatePhase::Idle | ColabStatePhase::Stopped) {
                state.phase = ColabStatePhase::Ready;
            }
        }
        let _ = save_state(&state);
    }

    let now = chrono::Utc::now().timestamp();
    let idle_rem = idle_remaining_secs(&state, now);
    let zero_burn_verified = usage.is_zero_burn() && sessions.is_empty();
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
    let zero_burn_verified = !state.phase.is_active() && usage.is_zero_burn();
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
    let _ = m;
    let state = load_state();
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
    let status_line = if snap.has_live_gpu() {
        format!(
            "Estado actual: **{}** · GPU `{}` · `{:.2} CU/hr`",
            snap.state.phase.label_es(),
            snap.active_gpu_label(),
            snap.usage.cu_per_hour
        )
    } else {
        format!(
            "Estado actual: **Apagada** · `0.00 CU/hr` · Auto-stop: **{} min**",
            snap.state.idle_timeout_mins
        )
    };
    let cli_line = if snap.cli_available {
        format!("CLI `colab`: **detectado** (`{}`)", snap.cli_mode)
    } else {
        format!("CLI `colab`: **pendiente** — {}", snap.cli_install_hint)
    };
    let eligible_line = format!(
        "GPUs habilitadas en tu cuenta: **{}**",
        snap.usage.eligible_gpus_summary()
    );
    format!(
        "### Google Colab GPU en Cockpit (0 GB en tu PC)\n\
         {status_line}\n\
         {eligible_line}\n\
         {cli_line}\n\n\
         **¿Cómo funciona?** Cockpit detecta automáticamente qué GPUs tiene habilitadas tu cuenta de Google (`T4` gratis, `L4`/`A100` Pro o `H100`/`G4` Pro+) y adapta el tamaño del modelo. Todo corre en `/content` efímero en la nube (`0 GB` en tu disco y `0 GB` en Google Drive) con túnel SSH local `127.0.0.1` (nunca `ngrok`).\n\n\
         **Perfiles disponibles:**\n\
         - **LLM Adaptativo (`auto|small|medium|large|ultra`):** `/colab start [auto|small|medium|large|ultra] [2.51|3.05|4.05] [--gpu t4|l4|a100|h100|g4]`\n\
           - `small` (`T4 16GB`, **Gratis/Pro**): `Qwen2.5-Coder 7B` (32K ctx).\n\
           - `medium` (`L4 24GB`, Pro): `Qwen2.5-Coder 14B` (64K ctx).\n\
           - `large` (`A100/H100`, Pro+): `Qwen2.5-Coder 32B` (64K ctx).\n\
           - `ultra` (`G4 96GB`, Pro+): `GLM-5.3` Project Maya (131K–262K ctx).\n\
         - **3D Efímero (`Hunyuan3D-2` / `TRELLIS` / `TripoSG`):** `/colab run 3d <imagen.png|prompt> [salida.glb] [--gpu auto|t4|l4|a100|h100|g4]` — adapta GPU automáticamente y **apaga la VM sola**.\n\
         - **Audio Efímero (SFX / Música / TTS / Demucs):** `/colab run audio <sfx|music|tts|stems> <prompt o ruta>` — descarga `.wav`/`.ogg` y **apaga la VM sola**.\n\n\
         **Control y costos:**\n\
         - `/colab status` — ver sesiones activas, GPUs habilitadas y `CU/hr` en vivo.\n\
         - `/colab stop [session_id]` — mata túneles, detiene la VM y verifica `0.00 CU/hr`.\n\
         - `/colab idle <min>` — cambia el auto-stop por inactividad (5–120 min; actual: **{} min**).\n\
         - También puedes elegir tamaño y gestionar todo con botones desde **Usos → Google Colab GPU**.",
        snap.state.idle_timeout_mins
    )
}
