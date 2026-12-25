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
    build_ssh_tunnel_command, cli_install_hint_for, diagnose_colab_error,
    merge_ccu_capabilities_from_text, parse_colab_exec_output, parse_colab_sessions,
    parse_colab_usage, probe_cli_availability, query_colab_usage_with_capabilities,
    resolve_effective_colab_bin, resolve_windows_colab_bin_in, strip_xssi_and_ansi,
    validate_local_endpoint, validate_remote_colab_path, windows_path_to_wsl,
    wsl_path_to_windows,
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
/// Consulta ambos de forma independiente para que un fallo parcial nunca oculte sesiones activas ni errores de auth.
pub fn refresh_status_snapshot() -> ColabStatusSnapshot {
    let mut state = load_state();
    let (cli_ok, cli_mode) = probe_cli_availability();
    let mut sessions = Vec::new();
    let mut usage = state.last_usage.clone().unwrap_or_default();

    let mut sessions_ok = false;
    let mut usage_ok = false;
    let mut probe_err: Option<String> = None;

    if cli_ok {
        match cli::run_colab_cli_full_with_timeout(&["sessions".into()], 25) {
            Ok((out, err)) => {
                let raw = if !out.is_empty() { out } else { err };
                sessions = parse_colab_sessions(&raw);
                sessions_ok = true;
            }
            Err(e) => {
                probe_err = Some(e);
            }
        }
        let skip_usage = probe_err
            .as_deref()
            .is_some_and(|e| matches!(diagnose_colab_error(e).kind, ColabErrorKind::AuthRequired | ColabErrorKind::Timeout));
        if !skip_usage {
            match cli::query_colab_usage_with_capabilities() {
                Ok(mut live) => {
                    live.active_sessions = live.active_sessions.max(sessions.len());
                    usage = live;
                    usage_ok = true;
                }
                Err(e) => {
                    if probe_err.is_none() {
                        probe_err = Some(e);
                    }
                }
            }
        }

        // A refresh may overlap a new job. Never replace the session ID with the
        // first assignment from the account; it could belong to a notebook.
        state = load_state();
        if usage_ok {
            state.last_usage = Some(usage.clone());
        }
        if let Some(err) = probe_err {
            state.last_error = Some(err);
        } else if sessions_ok && usage_ok {
            state.last_error = None;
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
        }
        let _ = save_state(&state);
    } else if state.last_error.is_none() {
        state.last_error = Some(format!(
            "`colab` CLI no disponible. {}",
            cli_install_hint_for(HostPlatform::current())
        ));
    }

    let now = chrono::Utc::now().timestamp();
    let idle_rem = idle_remaining_secs(&state, now);
    let zero_burn_verified = sessions_ok && usage_ok && usage.is_zero_burn() && sessions.is_empty();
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

fn resolve_local_transfer_path(working_dir: Option<&str>, raw: &str) -> PathBuf {
    let p = PathBuf::from(raw.trim());
    if p.is_absolute() {
        return p;
    }
    let base = working_dir
        .map(PathBuf::from)
        .filter(|d| d.exists())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join(p)
}

/// Provisiona o adjunta una sesión interactiva de Google Colab (`cockpit_colab(action: "connect")`).
pub fn connect_session(
    session_name: Option<&str>,
    gpu_override: Option<ColabGpu>,
) -> Result<ColabStatusSnapshot, String> {
    let _reservation = reserve_runner()?;
    let now = chrono::Utc::now().timestamp();
    let mut state = load_state();
    let desired_name = session_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            state
                .session_id
                .clone()
                .unwrap_or_else(|| "cockpit-runtime".to_string())
        });

    let live_usage = query_colab_usage_with_capabilities()
        .ok()
        .or_else(|| state.last_usage.clone())
        .unwrap_or_default();
    let chosen_gpu = resolve_adaptive_gpu(
        gpu_override,
        &[ColabGpu::T4, ColabGpu::L4, ColabGpu::A100, ColabGpu::G4, ColabGpu::H100],
        &live_usage.eligible_gpus,
        &live_usage.ineligible_gpus,
        ColabGpu::T4,
    )?;

    state.phase = ColabStatePhase::Provisioning;
    state.gpu = Some(chosen_gpu.label().into());
    state.started_at_utc = Some(now);
    state.last_activity_utc = now;
    state.last_error = None;
    let _ = save_state(&state);

    let mut args = vec![
        "new".into(),
        "-s".into(),
        desired_name.clone(),
        "--gpu".into(),
        chosen_gpu.cli_flag().into(),
    ];
    let mut start = cli::run_colab_cli_full_with_timeout(&args, 120);
    if gpu_override.is_none()
        && chosen_gpu != ColabGpu::T4
        && start
            .as_ref()
            .is_err_and(|e| diagnose_colab_error(e).kind == ColabErrorKind::CapacityUnavailable)
    {
        args[4] = ColabGpu::T4.cli_flag().into();
        state.gpu = Some(ColabGpu::T4.label().into());
        start = cli::run_colab_cli_full_with_timeout(&args, 120);
    }
    let (out, err) = match start {
        Ok(pair) => pair,
        Err(e) => {
            state.phase = ColabStatePhase::Error;
            state.last_error = Some(e.clone());
            let _ = save_state(&state);
            return Err(e);
        }
    };
    let combined = if !out.is_empty() { out } else { err };
    let sid = cli::extract_session_id(&combined).unwrap_or(desired_name);
    state.session_id = Some(sid);
    state.phase = ColabStatePhase::Ready;
    state.last_activity_utc = chrono::Utc::now().timestamp();
    state.last_error = None;
    let _ = save_state(&state);
    Ok(refresh_status_snapshot())
}

/// Ejecuta código Python en una sesión Colab activa (o provisiona una efímera si `ephemeral == true`
/// o no hay sesión activa, garantizando `colab stop` al terminar).
pub fn run_python_code(
    code: &str,
    session_id_override: Option<&str>,
    gpu_override: Option<ColabGpu>,
    timeout_secs: u32,
    ephemeral: bool,
) -> Result<ColabExecResult, String> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err("Proporciona `code` (o `script_path`) para ejecutar en Colab.".into());
    }
    let clamped_timeout = timeout_secs.clamp(10, 900);
    let state = load_state();
    let explicit_sid = session_id_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let existing_sid = explicit_sid.or_else(|| {
        if !ephemeral && state.phase.is_active() {
            state.session_id.clone()
        } else {
            None
        }
    });

    let started = std::time::Instant::now();
    if let Some(sid) = existing_sid {
        let (stdout, stderr) = cli::run_colab_exec_script_full(&sid, trimmed, clamped_timeout)?;
        touch_activity();
        return Ok(parse_colab_exec_output(
            &sid,
            false,
            &stdout,
            &stderr,
            started.elapsed().as_millis() as u64,
        ));
    }

    // Ephemeral session with guaranteed cleanup on any exit path.
    let _reservation = reserve_runner()?;
    let sid = format!(
        "cockpit-run-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let mut new_args = vec!["new".into(), "-s".into(), sid.clone()];
    if let Some(gpu) = gpu_override {
        new_args.extend(["--gpu".into(), gpu.cli_flag().into()]);
    }
    cli::run_colab_cli_full_with_timeout(&new_args, 120)?;
    let exec_res = cli::run_colab_exec_script_full(&sid, trimmed, clamped_timeout);
    let _ = cli::run_colab_cli_full_with_timeout(&["stop".into(), "-s".into(), sid.clone()], 45);
    let (stdout, stderr) = exec_res?;
    Ok(parse_colab_exec_output(
        &sid,
        true,
        &stdout,
        &stderr,
        started.elapsed().as_millis() as u64,
    ))
}

/// Sube un archivo local a una sesión Colab activa (`cockpit_colab(action: "upload")`).
pub fn upload_file(
    local_path: &str,
    remote_path_opt: Option<&str>,
    session_id_override: Option<&str>,
    working_dir: Option<&str>,
) -> Result<ColabTransferResult, String> {
    if local_path.trim().is_empty() {
        return Err("Falta `input_path` / `local_path` para subir a Colab.".into());
    }
    let local = resolve_local_transfer_path(working_dir, local_path);
    let meta = std::fs::metadata(&local)
        .map_err(|_| format!("Archivo local no encontrado para subir a Colab: {}", local.display()))?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!("El archivo local está vacío o no es un archivo regular: {}", local.display()));
    }
    let default_remote = local
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| format!("/content/{n}"))
        .unwrap_or_else(|| "/content/cockpit_upload.bin".to_string());
    let remote = validate_remote_colab_path(remote_path_opt.unwrap_or(&default_remote))?;

    let state = load_state();
    let sid = session_id_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(state.session_id)
        .ok_or("No hay sesión Colab activa. Ejecuta `cockpit_colab(action: \"connect\")` primero.")?;

    cli::run_colab_cli_full_with_timeout(
        &[
            "upload".into(),
            "-s".into(),
            sid.clone(),
            local.to_string_lossy().into_owned(),
            remote.clone(),
        ],
        180,
    )?;
    touch_activity();
    Ok(ColabTransferResult {
        ok: true,
        direction: "upload".into(),
        session_id: sid,
        local_path: local.to_string_lossy().into_owned(),
        remote_path: remote,
        bytes: meta.len(),
    })
}

/// Descarga un archivo desde una sesión Colab activa de forma atómica (`cockpit_colab(action: "download")`).
pub fn download_file(
    remote_path: &str,
    local_path: &str,
    session_id_override: Option<&str>,
    working_dir: Option<&str>,
) -> Result<ColabTransferResult, String> {
    let remote = validate_remote_colab_path(remote_path)?;
    if local_path.trim().is_empty() {
        return Err("Falta `output_path` / `local_path` para guardar la descarga de Colab.".into());
    }
    let local = resolve_local_transfer_path(working_dir, local_path);
    if let Some(parent) = local.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let state = load_state();
    let sid = session_id_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(state.session_id)
        .ok_or("No hay sesión Colab activa. Ejecuta `cockpit_colab(action: \"connect\")` primero.")?;

    let tmp = tempfile::NamedTempFile::new_in(local.parent().unwrap_or(std::path::Path::new(".")))
        .map_err(|e| e.to_string())?;
    cli::run_colab_cli_full_with_timeout(
        &[
            "download".into(),
            "-s".into(),
            sid.clone(),
            remote.clone(),
            tmp.path().to_string_lossy().into_owned(),
        ],
        180,
    )?;
    let bytes = tmp
        .path()
        .metadata()
        .map(|m| m.len())
        .unwrap_or(0);
    if bytes == 0 {
        return Err(format!("La descarga desde `{remote}` resultó vacía."));
    }
    tmp.persist(&local)
        .map_err(|e| format!("No se pudo guardar {}: {e}", local.display()))?;
    touch_activity();
    Ok(ColabTransferResult {
        ok: true,
        direction: "download".into(),
        session_id: sid,
        local_path: local.to_string_lossy().into_owned(),
        remote_path: remote,
        bytes,
    })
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
    let openai_url = format!("{}/v1", crate::http_client::loopback_origin(port));
    let anthropic_url = crate::http_client::loopback_origin(port);
    if validate_local_endpoint(&openai_url).is_err() {
        return Vec::new();
    }
    touch_activity();
    match kind {
        AgentKind::ClaudeCode => vec![
            ("ANTHROPIC_BASE_URL".into(), anthropic_url),
            ("ANTHROPIC_AUTH_TOKEN".into(), ["sk", "-local"].concat()),
        ],
        AgentKind::OpenCode | AgentKind::CodexCli => vec![
            ("OPENAI_BASE_URL".into(), openai_url),
            ("OPENAI_API_KEY".into(), ["sk", "-local"].concat()),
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
