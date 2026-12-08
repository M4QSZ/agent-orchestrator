//! Perfiles LLM adaptativos en Google Colab (T4 16GB gratis hasta G4 96GB + túnel SSH `127.0.0.1:18100`).

use std::time::{Duration, Instant};

use orchestrator_core::AgentKind;

use super::cli::{
    HostPlatform, build_colab_proxy_ssh_tunnel_command, extract_session_id, hidden_command,
    query_colab_usage_with_capabilities, resolve_effective_colab_bin, run_colab_cli,
    run_colab_exec_script, sh_quote, validate_local_endpoint,
};
use super::types::{
    ColabGpu, ColabLlmSize, ColabProfile, ColabStatePhase, ColabStatusSnapshot,
    DEFAULT_COLAB_LLM_PORT, DEFAULT_MAYA_REMOTE_PORT, Glm53Tier, ResolvedColabLlmPlan,
};
use super::{load_state, save_state, status_snapshot_from_state};

/// Ruta estándar de la llave SSH usada por `google-colab-cli`.
pub const COLAB_SSH_KEY_PATH: &str = "~/.ssh/id_ed25519_colab";

/// Nombre determinista de la sesión LLM en Google Colab (`colab new -s cockpit-llm --gpu <GPU>`).
pub const COLAB_LLM_SESSION_NAME: &str = "cockpit-llm";

/// Construye los argumentos `colab new` para la GPU seleccionada (sin `--high-mem`).
pub fn build_start_gpu_args(gpu: ColabGpu) -> Vec<String> {
    vec![
        "new".to_string(),
        "-s".into(),
        COLAB_LLM_SESSION_NAME.into(),
        "--gpu".into(),
        gpu.cli_flag().into(),
    ]
}

/// Construye los argumentos `colab new` para G4 sin `--high-mem` (regla de `colab-g4-glm53`).
pub fn build_start_g4_args() -> Vec<String> {
    let gpu = ColabGpu::G4;
    // G4 ya incluye ~96 GB VRAM + RAM dedicada; `--high-mem` no aplica.
    debug_assert!(!gpu.allows_high_mem_flag());
    build_start_gpu_args(gpu)
}

/// Genera el comando remoto para arrancar Project Maya en `:8090` dentro de `/content` (0 GB en el PC local).
pub fn build_glm53_remote_bootstrap_cmd(tier: Glm53Tier, ctx: u32) -> String {
    let tier_code = tier.code();
    format!(
        "mkdir -p /content/maya && \
         cd /content/maya && \
         export MAYA_TIER={tier_code} MAYA_CTX={ctx} MAYA_PORT={DEFAULT_MAYA_REMOTE_PORT} MAYA_HOST=127.0.0.1 && \
         if [ ! -d /content/tools ]; then git clone --depth 1 https://github.com/alesha-pro/tools.git /content/tools; fi && \
         nohup bash /content/tools/colab-g4-glm53/setup.sh --tier {tier_code} --ctx {ctx} --port {DEFAULT_MAYA_REMOTE_PORT} \
         >/content/maya/server.log 2>&1 &"
    )
}

/// Genera el comando remoto para instalar Ollama en `/content/ollama` (0 GB en el PC local),
/// descargar el modelo adecuado a la VRAM (`T4`/`L4`/`A100`/`H100`), crear el alias de Cockpit
/// y exponer `/v1` + `/v1/messages` únicamente en `127.0.0.1:8090` una vez descargado.
pub fn build_ollama_remote_bootstrap_cmd(
    ollama_tag: &str,
    model_alias: &str,
    ctx: u32,
) -> String {
    let tag_q = sh_quote(ollama_tag);
    let alias_q = sh_quote(model_alias);
    format!(
        "mkdir -p /content/ollama && \
         export OLLAMA_MODELS=/content/ollama OLLAMA_KEEP_ALIVE=30m OLLAMA_CONTEXT_LENGTH={ctx} && \
         if ! command -v ollama >/dev/null 2>&1; then curl -fsSL https://ollama.com/install.sh | sh >/content/ollama/install.log 2>&1; fi && \
         OLLAMA_HOST=127.0.0.1:11434 nohup ollama serve >/content/ollama/pull.log 2>&1 & \
         PULL_PID=$!; \
         for i in $(seq 1 30); do curl -fsS http://127.0.0.1:11434/api/tags >/dev/null 2>&1 && break; sleep 1; done && \
         OLLAMA_HOST=127.0.0.1:11434 ollama pull {tag_q} >/content/ollama/model_pull.log 2>&1 && \
         OLLAMA_HOST=127.0.0.1:11434 ollama cp {tag_q} {alias_q} >/dev/null 2>&1 && \
         kill $PULL_PID >/dev/null 2>&1 || true; sleep 1; \
         OLLAMA_HOST=127.0.0.1:{DEFAULT_MAYA_REMOTE_PORT} OLLAMA_MODELS=/content/ollama OLLAMA_KEEP_ALIVE=30m OLLAMA_CONTEXT_LENGTH={ctx} \
         nohup ollama serve >/content/ollama/server.log 2>&1 &"
    )
}

/// Sondea `http://127.0.0.1:<port>/v1/models` hasta recibir `200 OK` o agotar `max_wait_secs`.
pub fn wait_for_local_models_ready(local_port: u16, max_wait_secs: u64) -> Result<(), String> {
    let url = validate_local_endpoint(&format!("http://127.0.0.1:{local_port}/v1/models"))?;
    let deadline = Instant::now() + Duration::from_secs(max_wait_secs.max(1));
    let mut last_err = String::from("sin respuesta del túnel local");
    while Instant::now() < deadline {
        let req = crate::http_client::HttpRequest {
            method: "GET",
            url: &url,
            headers: &[],
            body: None,
            content_type: None,
            timeout_secs: 3,
            connect_timeout_secs: 2,
            max_bytes: 262_144,
            allow_http: true,
            proxy: None,
        };
        match crate::http_client::send(&req) {
            Ok(resp) if resp.status == 200 => return Ok(()),
            Ok(resp) => last_err = format!("HTTP {}", resp.status),
            Err(e) => last_err = e,
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err(format!(
        "Timeout esperando `200 OK` en `{url}` tras {max_wait_secs}s ({last_err})."
    ))
}

/// Registra cualquier plan LLM de Colab en `custom-models.json` y los proveedores loopback en `external-providers.json`.
pub fn register_colab_llm_plan(
    plan: &ResolvedColabLlmPlan,
    local_port: u16,
) -> Result<String, String> {
    let openai_url = validate_local_endpoint(&format!("http://127.0.0.1:{local_port}/v1"))?;
    let anthropic_url = validate_local_endpoint(&format!("http://127.0.0.1:{local_port}"))?;
    let model_id = plan.model_id.clone();
    let opencode_prefix = if plan.uses_maya { "colab-g4" } else { "colab" };
    let hint = format!(
        "Colab {} · {}K ctx · túnel local 127.0.0.1:{local_port} · 0 GB en disco PC",
        plan.gpu.label(),
        plan.ctx / 1024
    );

    // 1. Registrar en custom-models.json para Claude Code y OpenCode (chat + subagentes).
    let _ = crate::models::upsert_custom_model(crate::models::CustomModel {
        id: model_id.clone(),
        label: format!("{} (Claude)", plan.display_label),
        kind: AgentKind::ClaudeCode,
        hint: hint.clone(),
    });
    let _ = crate::models::upsert_custom_model(crate::models::CustomModel {
        id: format!("{opencode_prefix}/{model_id}"),
        label: format!("{} (OpenCode)", plan.display_label),
        kind: AgentKind::OpenCode,
        hint,
    });

    // 2. Registrar proveedores loopback estrictos en external-providers.json (reutilizando universal.rs).
    let _ = crate::provider_api::upsert_custom_provider(crate::provider_api::ExternalProviderConfig {
        id: "colab-llm-openai".into(),
        name: format!("Google Colab {} (OpenAI /v1)", plan.gpu.short_label()),
        protocol: crate::provider_api::UniversalProtocol::OpenAiCompat,
        base_url: openai_url,
        api_key_env: String::new(),
        default_model: model_id.clone(),
        prompt_caching: true,
        is_local: true,
    });
    let _ = crate::provider_api::upsert_custom_provider(crate::provider_api::ExternalProviderConfig {
        id: "colab-llm-anthropic".into(),
        name: format!(
            "Google Colab {} (Anthropic /v1/messages)",
            plan.gpu.short_label()
        ),
        protocol: crate::provider_api::UniversalProtocol::AnthropicNative,
        base_url: anthropic_url,
        api_key_env: String::new(),
        default_model: model_id.clone(),
        prompt_caching: true,
        is_local: true,
    });

    Ok(model_id)
}

/// Registra el modelo Colab GLM-5.3 en `custom-models.json` y los proveedores loopback en `external-providers.json`.
pub fn register_colab_llm_model(tier: Glm53Tier, local_port: u16) -> Result<String, String> {
    let plan = ColabLlmSize::Ultra.resolve_for(&[ColabGpu::G4], &[], Some(100.0), tier, None, None)?;
    register_colab_llm_plan(&plan, local_port)
}

/// Desregistra todos los modelos temporales de Colab LLM de `custom-models.json`.
pub fn unregister_colab_llm_models() {
    for tier in [Glm53Tier::T251, Glm53Tier::T305, Glm53Tier::T405] {
        let id = tier.model_id();
        let _ = crate::models::remove_custom_model(AgentKind::ClaudeCode, &id);
        let _ = crate::models::remove_custom_model(AgentKind::OpenCode, &format!("colab-g4/{id}"));
        let _ = crate::models::remove_custom_model(AgentKind::OpenCode, &format!("colab/{id}"));
    }
    for size in [ColabLlmSize::Small, ColabLlmSize::Medium, ColabLlmSize::Large] {
        let id = size.model_id(Glm53Tier::T251);
        let _ = crate::models::remove_custom_model(AgentKind::ClaudeCode, &id);
        let _ = crate::models::remove_custom_model(AgentKind::OpenCode, &format!("colab/{id}"));
    }
    if let Some(active_id) = load_state().model_id {
        let _ = crate::models::remove_custom_model(AgentKind::ClaudeCode, &active_id);
        let _ = crate::models::remove_custom_model(
            AgentKind::OpenCode,
            &format!("colab/{active_id}"),
        );
        let _ = crate::models::remove_custom_model(
            AgentKind::OpenCode,
            &format!("colab-g4/{active_id}"),
        );
    }
}

/// Mata un proceso de túnel local (por PID) sin ventanas visibles.
pub fn kill_pid_hidden(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = hidden_command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hidden_command("kill")
            .args(["-TERM", &pid.to_string()])
            .output();
    }
}

/// Provisiona una VM Colab LLM adaptada a la cuenta (`Auto` o tamaño elegido `Small`/`Medium`/`Large`/`Ultra`),
/// arranca Ollama (T4/L4/A100/H100) o Project Maya (G4 Ultra), abre túnel SSH estricto `127.0.0.1:<port> -> :8090`,
/// espera `200 OK` en `/v1/models` y registra el modelo en Cockpit.
pub fn start_llm_adaptive(
    size: ColabLlmSize,
    tier: Glm53Tier,
    gpu_override: Option<ColabGpu>,
    ctx_override: Option<u32>,
    port_override: Option<u16>,
) -> Result<ColabStatusSnapshot, String> {
    let local_port = port_override.unwrap_or(DEFAULT_COLAB_LLM_PORT);
    let _ = validate_local_endpoint(&format!("http://127.0.0.1:{local_port}/v1"))?;
    let now = chrono::Utc::now().timestamp();

    let mut state = load_state();
    // 0. Consultar capacidades reales de la cuenta (`eligibleGpus` + saldo CU) para adaptar automáticamente.
    let live_usage = query_colab_usage_with_capabilities()
        .ok()
        .or_else(|| state.last_usage.clone())
        .unwrap_or_default();
    if !live_usage.eligible_gpus.is_empty() || live_usage.remaining_cu.is_some() {
        state.last_usage = Some(live_usage.clone());
    }

    let plan = match size.resolve_for(
        &live_usage.eligible_gpus,
        &live_usage.ineligible_gpus,
        live_usage.remaining_cu,
        tier,
        gpu_override,
        ctx_override,
    ) {
        Ok(p) => p,
        Err(e) => {
            state.phase = ColabStatePhase::Error;
            state.last_error = Some(e.clone());
            let _ = save_state(&state);
            return Err(e);
        }
    };

    if let Some(old_pid) = state.tunnel_pid.take() {
        kill_pid_hidden(old_pid);
    }
    state.last_error = None;
    state.preferred_llm_size = size;
    state.preferred_glm53_tier = tier;
    state.phase = ColabStatePhase::Provisioning;
    state.active_profile = Some(ColabProfile::Llm {
        size: plan.effective_size,
        gpu: plan.gpu,
        model_id: plan.model_id.clone(),
        ctx: plan.ctx,
        local_port,
    });
    state.gpu = Some(plan.gpu.label().into());
    state.local_port = local_port;
    state.started_at_utc = Some(now);
    state.last_activity_utc = now;
    let _ = save_state(&state);

    // 1. Provisionar VM con la GPU adaptada (`colab new -s cockpit-llm --gpu <GPU>`).
    let start_out = match run_colab_cli(&build_start_gpu_args(plan.gpu)) {
        Ok(out) => out,
        Err(e) => {
            state.phase = ColabStatePhase::Error;
            state.last_error = Some(e.clone());
            let _ = save_state(&state);
            return Err(e);
        }
    };
    let session_id =
        extract_session_id(&start_out).unwrap_or_else(|| COLAB_LLM_SESSION_NAME.into());
    state.session_id = Some(session_id.clone());
    let _ = save_state(&state);

    // 2. Arrancar servidor LLM en `/content` remoto (Ollama para T4/L4/A100/H100 o Project Maya para G4 Ultra).
    let bootstrap_cmd = if plan.uses_maya {
        build_glm53_remote_bootstrap_cmd(plan.glm53_tier.unwrap_or(tier), plan.ctx)
    } else {
        build_ollama_remote_bootstrap_cmd(&plan.backend_model, &plan.model_id, plan.ctx)
    };
    let bootstrap_py = format!(
        "import subprocess\ncmd = {bootstrap_cmd:?}\nsubprocess.Popen(['bash', '-lc', cmd], start_new_session=True)\nprint('COCKPIT_COLAB_LLM_LAUNCHED')\n"
    );
    if let Err(e) = run_colab_exec_script(&session_id, &bootstrap_py) {
        state.phase = ColabStatePhase::Error;
        state.last_error = Some(e.clone());
        let _ = save_state(&state);
        return Err(e);
    }

    // 3. Abrir túnel SSH local estricto 127.0.0.1:<local_port> -> 127.0.0.1:8090 vía `colab ssh --proxy-mode`.
    state.phase = ColabStatePhase::Tunneling;
    let _ = save_state(&state);

    let platform = HostPlatform::current();
    let effective_colab_bin = resolve_effective_colab_bin(platform);
    let wsl_distro = std::env::var("COCKPIT_COLAB_WSL_DISTRO").ok();
    let identity_opt = resolve_existing_colab_ssh_key();
    let tunnel_inv = build_colab_proxy_ssh_tunnel_command(
        &session_id,
        local_port,
        DEFAULT_MAYA_REMOTE_PORT,
        effective_colab_bin.as_deref(),
        identity_opt.as_deref(),
        platform,
        wsl_distro.as_deref(),
    );
    let child = hidden_command(&tunnel_inv.program)
        .args(&tunnel_inv.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| {
            state.phase = ColabStatePhase::Error;
            state.last_error = Some(format!("No se pudo lanzar el túnel SSH local: {e}"));
            let _ = save_state(&state);
            format!("No se pudo lanzar el túnel SSH local: {e}")
        })?;
    state.tunnel_pid = Some(child.id());
    let _ = save_state(&state);

    // 4. Esperar `200 OK` en `/v1/models` (permite override corto para pruebas/cold start largo).
    let default_wait = if plan.uses_maya { 1_200 } else { 600 };
    let wait_secs = std::env::var("COCKPIT_COLAB_READY_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(default_wait);
    if let Err(e) = wait_for_local_models_ready(local_port, wait_secs) {
        state.phase = ColabStatePhase::Error;
        state.last_error = Some(e.clone());
        let _ = save_state(&state);
        return Err(e);
    }

    // 5. Registrar modelo automáticamente en custom-models.json + external-providers.json.
    let model_id = register_colab_llm_plan(&plan, local_port)?;
    state.model_id = Some(model_id);
    state.phase = ColabStatePhase::Ready;
    state.last_activity_utc = chrono::Utc::now().timestamp();
    if let Ok(usage) = query_colab_usage_with_capabilities() {
        state.last_usage = Some(usage);
    }
    let _ = save_state(&state);

    Ok(status_snapshot_from_state(state, true))
}

/// Provisiona Colab G4 (perfil Ultra `llm-glm53`), arranca Project Maya y abre túnel local.
pub fn start_llm_glm53(
    tier: Glm53Tier,
    ctx_override: Option<u32>,
    port_override: Option<u16>,
) -> Result<ColabStatusSnapshot, String> {
    start_llm_adaptive(
        ColabLlmSize::Ultra,
        tier,
        Some(ColabGpu::G4),
        ctx_override,
        port_override,
    )
}

fn resolve_existing_colab_ssh_key() -> Option<String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)?;
    let custom = home.join(".ssh").join("id_ed25519_colab");
    if custom.is_file() {
        return Some(custom.to_string_lossy().into_owned());
    }
    None
}

/// Detiene una sesión Colab específica (o la activa), mata túneles, limpia modelos y verifica `0.00/hr`.
pub fn stop_session(session_id_override: Option<&str>) -> Result<ColabStatusSnapshot, String> {
    let mut state = load_state();
    state.phase = ColabStatePhase::Stopping;
    let _ = save_state(&state);

    if let Some(pid) = state.tunnel_pid.take() {
        kill_pid_hidden(pid);
    }

    let target = session_id_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| state.session_id.clone());

    let stop_args = match target {
        Some(ref sid) => vec!["stop".to_string(), "-s".into(), sid.clone()],
        None => vec!["stop".to_string(), "--all".into()],
    };
    let stop_res = run_colab_cli(&stop_args);

    unregister_colab_llm_models();

    let usage_after = query_colab_usage_with_capabilities().unwrap_or_default();

    state.active_profile = None;
    state.session_id = None;
    state.gpu = None;
    state.model_id = None;
    state.started_at_utc = None;
    state.last_usage = Some(usage_after.clone());

    match stop_res {
        Ok(_) => {
            state.phase = ColabStatePhase::Stopped;
            if !usage_after.is_zero_burn() {
                state.last_error = Some(format!(
                    "Aviso: `colab usage` aún reporta {:.2} CU/hr tras `colab stop`. Verifica con `/colab stop`.",
                    usage_after.cu_per_hour
                ));
            } else {
                state.last_error = None;
            }
            let _ = save_state(&state);
            Ok(status_snapshot_from_state(state, true))
        }
        Err(e) => {
            state.phase = if usage_after.is_zero_burn() {
                ColabStatePhase::Stopped
            } else {
                ColabStatePhase::Error
            };
            state.last_error = Some(e.clone());
            let _ = save_state(&state);
            Err(e)
        }
    }
}
