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
    let tel = collect_live_telemetry_array(proxy.as_deref());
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

pub(super) fn handle_cockpit_timer(args: &Value) -> Value {
    let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_else(|_| "active".into());
    match args.get("action").and_then(Value::as_str) {
        Some("set") => {
            let delay = args.get("delay_secs").and_then(Value::as_u64).unwrap_or(60);
            let label = args.get("label").and_then(Value::as_str).unwrap_or_default();
            let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or_default();
            match crate::timers::set_timer(&tid, delay, label, prompt) {
                Ok(t) => ok_text(json!({ "ok": true, "timer": t }).to_string()),
                Err(e) => err_text(e),
            }
        }
        Some("list") => {
            let timers = crate::timers::list_timers(Some(&tid));
            ok_text(json!({ "timers": timers }).to_string())
        }
        Some("cancel") => {
            if let Some(id) = args.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                match crate::timers::cancel_timer(id) {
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
