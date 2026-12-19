//! Consulta al oráculo (`cockpit_ask_oracle`), temporizador y derivación remota (`cockpit_offload`).

use super::*;

pub(super) fn handle_offload(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
    let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
    let peer = args.get("peer").and_then(Value::as_str);
    let project = args.get("project").and_then(Value::as_str);
    let thread_id = args.get("thread_id").and_then(Value::as_str);
    let title = args.get("title").and_then(Value::as_str);
    let model = args.get("model").and_then(Value::as_str);
    let effort = args.get("effort").and_then(Value::as_str);
    let focus = args.get("focus").and_then(Value::as_bool).unwrap_or(false);
    let max_turns = args
        .get("max_turns")
        .and_then(Value::as_u64)
        .unwrap_or(3) as usize;
    match action {
        "dispatch" => {
            if prompt.trim().is_empty() {
                return err_text("Missing `prompt` for `cockpit_offload(action:'dispatch')`.".into());
            }
            match crate::offload::dispatch_to_peer_ex(prompt, peer, project, thread_id, None) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "dispatch_local" => {
            match crate::offload::dispatch_local(
                prompt, project, thread_id, title, model, effort, None, focus,
            ) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "chats" => {
            let local_chats = crate::offload::inspect_local_chats(thread_id, max_turns);
            let remote_peers = crate::offload::inspect_remote_chats(peer, thread_id, max_turns)
                .unwrap_or_else(|e| json!({ "error": e }));
            let local_res = crate::resource_guard::snapshot();
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "game_mode": crate::offload::is_game_mode(),
                    "local_resources": local_res.label(),
                    "local_ram_pct": local_res.ram_used_pct,
                    "local_chats": local_chats,
                    "remote_peers": remote_peers,
                }))
                .unwrap_or_default(),
            )
        }
        "watch" => {
            let Some(tid) = thread_id.filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `thread_id` for `cockpit_offload(action:'watch')`.".into());
            };
            match crate::offload::watch_chat(tid, peer, max_turns.max(4)) {
                Ok(val) => ok_text(serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "game_mode" => {
            if let Some(enabled) = args.get("enabled").and_then(Value::as_bool)
                && let Err(e) = crate::offload::set_game_mode(enabled)
            {
                return err_text(e);
            }
            let current = crate::offload::is_game_mode();
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "game_mode": current,
                    "paired_peers": crate::remote_client::load_peers().len(),
                }))
                .unwrap_or_default(),
            )
        }
        _ => {
            let decision = crate::offload::evaluate_offload(prompt, force);
            let sccache = crate::offload::detect_sccache_path();
            let peers_health = crate::offload::list_peers_health();
            let lan_discovered = if peers_health.is_empty() {
                crate::remote_client::discover_lan_peers(350)
            } else {
                Vec::new()
            };
            ok_text(
                serde_json::to_string_pretty(&json!({
                    "game_mode": crate::offload::is_game_mode(),
                    "decision": decision,
                    "sccache_detected": sccache,
                    "paired_peers": peers_health,
                    "lan_discovered": lan_discovered,
                }))
                .unwrap_or_default(),
            )
        }
    }
}


pub(super) fn handle_ask_oracle(args: &Value) -> Value {
    let Some(question) = args.get("question").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
        return err_text("cockpit_ask_oracle requires a non-empty `question`.".into());
    };
    let cwd = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let mut context_blocks = Vec::new();
    if let Some(files) = args.get("files").and_then(Value::as_array) {
        for raw in files.iter().filter_map(Value::as_str).take(5) {
            let p = if std::path::Path::new(raw).is_absolute() {
                std::path::PathBuf::from(raw)
            } else {
                cwd.join(raw)
            };
            if crate::hooks::is_sensitive_path(&p) {
                continue;
            }
            if let Ok(content) = std::fs::read_to_string(&p) {
                let compact = if content.len() > 3_200 {
                    crate::code_intel::extract_skeleton_focused(&p, &content, false, Some(120), Some(question))
                } else {
                    content
                };
                let clipped: String = compact.chars().take(3_200).collect();
                context_blocks.push(format!("### {}\n{}", raw, clipped));
            }
        }
    }

    let proxy = router::detect_live_proxy_url();
    let tel = collect_live_telemetry_array_cached(proxy.as_deref());
    let bench = router::load_benchmarks();
    let disc = models::load_discovered_models();
    let budgets = router::compute_engine_budgets(&tel, [None, None, None, None]);

    // Prefer a healthy Flagship model (Opus > GPT-6.1 Sol > Gemini Hydrogen), falling back to auto-router.
    let preferred: &[(orchestrator_core::AgentKind, &str)] = &[
        (orchestrator_core::AgentKind::ClaudeCode, "claude-opus-5-5"),
        (orchestrator_core::AgentKind::CodexCli, "gpt-6.1-sol"),
        (orchestrator_core::AgentKind::Antigravity, "gemini-4-hydrogen-medium"),
        (orchestrator_core::AgentKind::ClaudeCode, "claude-sonnet-5-5"),
    ];
    let picked = preferred
        .iter()
        .find(|(k, _)| {
            let b = budgets.iter().find(|b| b.kind == *k);
            b.is_some_and(|b| b.logged_in && b.remaining_pct.unwrap_or(50.0) >= 12.0)
        })
        .map(|(k, m)| (*k, (*m).to_string()))
        .or_else(|| {
            router::pick_auto_subagent_for(question, true, &tel, &bench, &disc)
                .map(|(k, m, _)| (k, m))
        });

    let Some((kind, model)) = picked else {
        return err_text("No hay modelos flagship/disponibles con cuota sana para Oracle.".into());
    };

    let mut prompt = String::from(
        "[ORACLE · SOLO LECTURA] Responde como arquitecto senior: diagnóstico directo, riesgos concretos y recomendación accionable en <=15 líneas. No edites archivos.\n\n",
    );
    prompt.push_str("PREGUNTA:\n");
    prompt.push_str(question);
    if !context_blocks.is_empty() {
        prompt.push_str("\n\nCONTEXTO COMPACTO:\n");
        prompt.push_str(&context_blocks.join("\n\n"));
    }

    let mut spec = orchestrator_core::AgentLaunchSpec::new(kind, prompt, cwd);
    spec.model = Some(model.clone());
    spec.lean_mcp = true;
    spec.permission_profile = orchestrator_core::PermissionProfile::SafeReadOnly;
    spec.pc_control = false;
    spec.proxy_url = proxy;
    spec.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));

    let started = Instant::now();
    match agent_runner::run_delegated_subagent(spec, 120) {
        Ok(res) => {
            let elapsed_ms = started.elapsed().as_millis() as u64;
            ok_text(format!(
                "[Oracle: {} ({}) · {}ms]\n\n{}",
                kind.display_name(),
                model,
                elapsed_ms,
                res.output.trim()
            ))
        }
        Err(e) => err_text(format!("Oracle ({}) falló: {e}", model)),
    }
}

fn parse_timer_delay_secs(args: &Value) -> Option<u64> {
    for key in ["delay_secs", "seconds", "duration_secs", "duration", "secs"] {
        if let Some(v) = args.get(key) {
            if let Some(n) = v.as_u64() {
                return Some(n);
            }
            if let Some(f) = v.as_f64().filter(|f| f.is_finite() && *f >= 0.0) {
                return Some(f.round() as u64);
            }
            if let Some(s) = v.as_str().and_then(|s| s.trim().parse::<u64>().ok()) {
                return Some(s);
            }
        }
    }
    None
}

fn infer_timer_action(args: &Value) -> &'static str {
    match args
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some("set" | "create" | "start" | "add") => "set",
        Some("list" | "get" | "status") => "list",
        Some("cancel" | "stop" | "delete" | "remove" | "clear") => "cancel",
        Some(_) => "",
        None => {
            if parse_timer_delay_secs(args).is_some()
                || args
                    .get("prompt")
                    .or_else(|| args.get("message"))
                    .or_else(|| args.get("label"))
                    .or_else(|| args.get("title"))
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
            {
                "set"
            } else if args
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
            {
                "cancel"
            } else {
                "list"
            }
        }
    }
}

pub(super) fn handle_cockpit_timer(args: &Value) -> Value {
    let Some(tid) = crate::resource_guard::bridge_thread() else {
        return err_text("Abre un chat para gestionar sus temporizadores.".into());
    };
    match infer_timer_action(args) {
        "set" => {
            let delay = parse_timer_delay_secs(args).unwrap_or(60);
            let label = args
                .get("label")
                .or_else(|| args.get("title"))
                .or_else(|| args.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let prompt = args
                .get("prompt")
                .or_else(|| args.get("message"))
                .or_else(|| args.get("reason"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            match crate::timers::set_timer(&tid, delay, label, prompt) {
                Ok(t) => ok_text(json!({ "ok": true, "timer": t }).to_string()),
                Err(e) => err_text(e),
            }
        }
        "list" => {
            let timers = crate::timers::list_timers(Some(&tid));
            ok_text(json!({ "timers": timers }).to_string())
        }
        "cancel" => {
            if let Some(id) = args.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                match crate::timers::cancel_owned_timer(id, &tid) {
                    Ok(removed) => ok_text(json!({ "ok": true, "removed": removed, "id": id }).to_string()),
                    Err(e) => err_text(e),
                }
            } else {
                match crate::timers::cancel_thread_timers(&tid) {
                    Ok(count) => ok_text(json!({ "ok": true, "removed_count": count }).to_string()),
                    Err(e) => err_text(e),
                }
            }
        }
        _ => err_text("action debe ser 'set', 'list' o 'cancel'.".into()),
    }
}

/// Genera un plan compacto de implementación y verificación (<=4 pasos):
/// 1) Usa Gemini API (`GEMINI_API_KEY` de env o BYOK guardado en Cockpit) si está disponible.
/// 2) Si no hay `GEMINI_API_KEY`, cae automáticamente al proveedor ya conectado en Cockpit
///    (OpenCode Zen Gratis -> AGY Gemini Flash -> Claude -> Codex) sin exigir env vars extra.
pub(super) fn handle_gemini_plan(args: &Value, depth: u32) -> Value {
    let task = args.get("task").and_then(Value::as_str).unwrap_or_default().trim();
    if task.is_empty() {
        return err_text("cockpit_gemini_plan requiere un `task` no vacío.".into());
    }
    match crate::provider_api::gemini_plan(task) {
        Ok(result) => return ok_text(result.to_string()),
        Err(api_err) => {
            if depth > 0 {
                return err_text(api_err);
            }
            let cwd = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
            let proxy = router::detect_live_proxy_url();
            let tel = collect_live_telemetry_array_cached(proxy.as_deref());
            let bench = router::load_benchmarks();
            let disc = models::load_discovered_models();
            let budgets = router::compute_engine_budgets(&tel, [None, None, None, None]);

            let preferred: &[(orchestrator_core::AgentKind, &str)] = &[
                (orchestrator_core::AgentKind::OpenCode, "opencode/deepseek-v4.1-flash-free"),
                (orchestrator_core::AgentKind::Antigravity, "gemini-3.8-flash"),
                (orchestrator_core::AgentKind::ClaudeCode, "claude-haiku-4-5"),
                (orchestrator_core::AgentKind::CodexCli, "gpt-6-luna"),
            ];
            let picked = preferred
                .iter()
                .find(|(k, _)| {
                    let b = budgets.iter().find(|b| b.kind == *k);
                    b.is_some_and(|b| b.logged_in && b.remaining_pct.unwrap_or(50.0) >= 8.0)
                })
                .map(|(k, m)| (*k, (*m).to_string()))
                .or_else(|| {
                    router::pick_auto_subagent_for(task, true, &tel, &bench, &disc)
                        .map(|(k, m, _)| (k, m))
                });

            let Some((kind, model)) = picked else {
                return err_text(format!(
                    "{api_err} (Tampoco se encontró un proveedor CLI conectado con cuota disponible para fallback)."
                ));
            };

            let clipped_task: String = task.chars().take(6000).collect();
            let prompt = format!(
                "[PLANNER · SOLO LECTURA] Genera un plan compacto en español (máximo 4 pasos). \
                 Para cada paso separa lectura, edición puntual y verificación (checks/evidencia). \
                 Recomienda un modelo barato/gratis para lo simple y más fuerte solo si la complejidad lo justifica. \
                 No edites archivos ni ejecutes comandos.\n\nTAREA:\n{clipped_task}"
            );
            let mut spec = orchestrator_core::AgentLaunchSpec::new(kind, prompt, cwd);
            spec.model = Some(model.clone());
            spec.lean_mcp = true;
            spec.permission_profile = orchestrator_core::PermissionProfile::SafeReadOnly;
            spec.pc_control = false;
            spec.proxy_url = proxy;
            spec.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));

            match agent_runner::run_delegated_subagent(spec, 60) {
                Ok(res) if !res.output.trim().is_empty() => ok_text(
                    json!({
                        "plan": res.output.trim(),
                        "provider": format!("{}/{}", kind.display_name(), model),
                        "fallback_used": true,
                        "gemini_api_note": api_err
                    })
                    .to_string(),
                ),
                Ok(_) => err_text(format!("{api_err} · Fallback ({model}) devolvió respuesta vacía.")),
                Err(fe) => err_text(format!("{api_err} · Fallback ({model}) falló: {fe}")),
            }
        }
    }
}

/// Genera o edita una imagen directamente con **Nano Banana** (Gemini Image API en Rust puro,
/// sin abrir navegador ni requerir Python). Guarda el PNG en disco y devuelve su ruta absoluta
/// para que Cockpit muestre la miniatura + botón Descargar en 1 clic.
pub(super) fn handle_generate_image(args: &Value) -> Value {
    let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or_default().trim();
    if prompt.is_empty() {
        return err_text("cockpit_generate_image requiere un `prompt` no vacío.".into());
    }
    let model = args
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let aspect_ratio = args
        .get("aspect_ratio")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let cwd = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let reference_image = args
        .get("reference_image")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| {
            let p = std::path::PathBuf::from(raw);
            if p.is_absolute() { p } else { cwd.join(p) }
        });

    let out_path = if let Some(raw_out) = args
        .get("out_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let p = std::path::PathBuf::from(raw_out);
        if p.is_absolute() { p } else { cwd.join(p) }
    } else {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let slug: String = prompt
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
            .take(28)
            .collect::<String>()
            .trim()
            .replace(' ', "_")
            .to_ascii_lowercase();
        let clean_slug = if slug.is_empty() { "imagen".to_string() } else { slug };
        let base_dir = if cwd.is_dir() {
            cwd.join("generated_images")
        } else {
            crate::attachments::attachments_dir()
        };
        base_dir.join(format!("nano_banana_{clean_slug}_{ts}.png"))
    };

    match crate::provider_api::gemini_generate_image(
        prompt,
        model,
        aspect_ratio,
        reference_image.as_deref(),
        &out_path,
    ) {
        Ok(res) => {
            let mut msg = format!(
                "Imagen generada con Nano Banana (`{}` · {} bytes · {}).\nArchivo guardado: `{}`",
                res.model,
                res.bytes,
                res.mime_type,
                res.path.display()
            );
            if let Some(cap) = res.caption {
                msg.push_str(&format!("\nNota del modelo: {cap}"));
            }
            ok_text(msg)
        }
        Err(e) => {
            if e.contains("GEMINI_API_KEY") {
                err_text(format!(
                    "{e}\n\nPara generar imágenes con Nano Banana sin abrir el navegador:\n\
                     1) Pega tu GEMINI_API_KEY gratis de Google AI Studio en **Ajustes → Voz en Vivo / Gemini API Key** (o env `GEMINI_API_KEY`), y vuelve a llamar `cockpit_generate_image`.\n\
                     2) Si este turno corre en Antigravity (`agy`), puedes usar su subagente integrado `image-generator` directamente sin abrir navegador."
                ))
            } else {
                err_text(format!("cockpit_generate_image falló: {e}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_infers_action_and_duration_aliases() {
        assert_eq!(infer_timer_action(&json!({ "seconds": 30 })), "set");
        assert_eq!(parse_timer_delay_secs(&json!({ "seconds": 30 })), Some(30));
        assert_eq!(parse_timer_delay_secs(&json!({ "duration_secs": "45" })), Some(45));
        assert_eq!(infer_timer_action(&json!({ "id": "t-1" })), "cancel");
        assert_eq!(infer_timer_action(&json!({})), "list");
        assert_eq!(infer_timer_action(&json!({ "action": "bogus" })), "");
    }
}
