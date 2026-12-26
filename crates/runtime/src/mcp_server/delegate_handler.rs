//! Manejadores MCP de delegación de subagentes (`cockpit_delegate_agent`) y benchmarks reales.

use super::*;

pub(super) fn resolve_subagent_effort(
    explicit_effort: Option<&str>,
    policy: &str,
    pin_model: Option<&str>,
    model: &str,
    pin_effort: Option<&str>,
    task: &str,
    read_only: bool,
    delegate_intent: router::DelegateIntent,
    delegate_task_class: router::TaskClass,
) -> Option<String> {
    let valid_level = |raw: &str| match raw.trim().to_ascii_lowercase().as_str() {
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" => Some("xhigh"),
        "max" => Some("max"),
        "ultra" => Some("ultra"),
        _ => None,
    };
    if let Some(level) = explicit_effort.and_then(valid_level) {
        return Some(level.to_owned());
    }
    let norm_policy =
        crate::app_settings::normalize_subagent_effort_policy(policy).unwrap_or("auto");
    let chosen = match norm_policy {
        "inherit" => {
            if pin_model == Some(model) {
                pin_effort.and_then(valid_level)
            } else {
                None
            }
            .unwrap_or_else(|| {
                router::recommend_delegate_effort(
                    task,
                    read_only,
                    delegate_intent,
                    delegate_task_class,
                )
            })
        }
        "low" | "medium" | "high" | "xhigh" | "max" | "ultra" => norm_policy,
        _ => router::recommend_delegate_effort(
            task,
            read_only,
            delegate_intent,
            delegate_task_class,
        ),
    };
    Some(chosen.to_owned())
}

pub(super) fn should_auto_isolate_worktree(
    read_only: bool,
    explicit_isolate: Option<bool>,
    repo_root: Option<&std::path::Path>,
    parent_run_id: Option<&str>,
    active_sessions: &[crate::coordination::ActiveSession],
) -> bool {
    if read_only {
        return false;
    }
    if let Some(explicit) = explicit_isolate {
        return explicit;
    }
    let Some(root) = repo_root else {
        return false;
    };
    let root_norm = root.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    active_sessions.iter().any(|s| {
        if !matches!(s.status.as_str(), "Trabajando" | "running") {
            return false;
        }
        if parent_run_id.is_some_and(|p| s.run_id == p) {
            return false;
        }
        if s.parent_run.is_none() {
            return false;
        }
        let s_dir = s
            .working_dir
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        s_dir == root_norm || s_dir.starts_with(&format!("{root_norm}/"))
    })
}

pub(super) fn handle_delegate_agent(args: &Value) -> Value {
    if !coordination_allowed(current_delegate_depth()) {
        return err_text("Coordinator disabled for this turn.".into());
    }
    // Support parallel batch delegation (`tasks: [...]`, max 5 workers) in 1 MCP call.
    const MAX_PARALLEL_DELEGATE_WORKERS: usize = 5;
    if let Some(batch) = args.get("tasks").and_then(Value::as_array) {
        if batch.is_empty() {
            return err_text("`tasks` array is empty.".into());
        }
        if batch.len() > MAX_PARALLEL_DELEGATE_WORKERS {
            return err_text(format!(
                "At most {MAX_PARALLEL_DELEGATE_WORKERS} parallel workers may be launched per `tasks` batch."
            ));
        }
        let mut workers = Vec::with_capacity(batch.len());
        let mut task_ids = Vec::with_capacity(batch.len());
        for (idx, item) in batch.iter().enumerate() {
            let mut sub_args = if item.is_object() {
                item.clone()
            } else if let Some(s) = item.as_str() {
                json!({ "task": s })
            } else {
                return err_text(format!("Invalid worker spec at tasks[{idx}]."));
            };
            if let Some(obj) = sub_args.as_object_mut() {
                obj.insert("background".into(), Value::Bool(true));
                // Inherit shared batch defaults if omitted on individual worker item.
                for shared_key in ["working_dir", "read_only", "permission_profile", "engine", "model", "effort", "bridges", "concise", "lean", "expand_skills", "isolate_worktree", "timeout_secs"] {
                    if !obj.contains_key(shared_key)
                        && let Some(val) = args.get(shared_key)
                    {
                        obj.insert(shared_key.into(), val.clone());
                    }
                }
            }
            let res = handle_delegate_agent_single(&sub_args);
            let is_err = res.get("isError").and_then(Value::as_bool).unwrap_or(false);
            let text = res["content"][0]["text"].as_str().unwrap_or("");
            if is_err {
                workers.push(json!({ "index": idx, "ok": false, "error": text }));
            } else if let Ok(parsed) = serde_json::from_str::<Value>(text) {
                if let Some(tid) = parsed.get("task_id").and_then(Value::as_str) {
                    task_ids.push(tid.to_string());
                }
                workers.push(parsed);
            } else {
                workers.push(json!({ "index": idx, "ok": true, "raw": text }));
            }
        }
        let any_ok = !task_ids.is_empty();
        let hint = if task_ids.is_empty() {
            "No background workers started; inspect errors above.".to_string()
        } else {
            format!(
                "Poll all workers together with cockpit_tasks(action:'delegate_status', ids:{}, wait_secs:30).",
                serde_json::to_string(&task_ids).unwrap_or_default()
            )
        };
        let payload = json!({
            "ok": any_ok,
            "parallel": true,
            "launched": task_ids.len(),
            "task_ids": task_ids,
            "workers": workers,
            "hint": hint,
        });
        return if any_ok {
            ok_text(payload.to_string())
        } else {
            err_text(payload.to_string())
        };
    }
    handle_delegate_agent_single(args)
}

pub(super) fn extract_delegate_task(args: &Value) -> Option<&str> {
    ["task", "brief", "prompt", "instructions", "description"]
        .into_iter()
        .find_map(|key| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        })
}

fn handle_delegate_agent_single(args: &Value) -> Value {
    let Some(task) = extract_delegate_task(args) else {
        return err_text("Missing `task`".into());
    };
    let requested = ["working_dir", "cwd", "dir"]
        .into_iter()
        .find_map(|key| {
            args.get(key)
                .and_then(Value::as_str)
                .filter(|path| !path.trim().is_empty())
        });
    let scoped = std::env::var_os("COCKPIT_COORD_PROJECT").map(std::path::PathBuf::from);
    let parent_profile = std::env::var("COCKPIT_PERMISSION_PROFILE").ok();
    let requested_profile = args.get("permission_profile").and_then(Value::as_str);
    let mut subagent_profile = resolve_subagent_permission_profile(
        parent_profile.as_deref(),
        args["read_only"].as_bool().unwrap_or(false),
        requested_profile,
    );
    if scoped.is_some() && std::env::var("COCKPIT_COORD_WRITE").as_deref() != Ok("1") {
        subagent_profile = orchestrator_core::PermissionProfile::SafeReadOnly;
    }
    let read_only = subagent_profile == orchestrator_core::PermissionProfile::SafeReadOnly;
    let cwd = if let Some(scope) = &scoped {
        let open_projects = if read_only || is_general_chats_scope(scope) {
            load_open_projects_from_index()
        } else {
            Vec::new()
        };
        match delegate_project_in_scope(scope, requested, read_only, &open_projects) {
            Ok(cwd) => cwd,
            Err(error) => return err_text(error),
        }
    } else {
        resolve_fs_path(requested)
    };

    let verify_cmd = args
        .get("verify_cmd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref vcmd) = verify_cmd {
        if read_only {
            return err_text(
                "Permission denied: `verify_cmd` is forbidden when `read_only` / `SafeReadOnly` is active."
                    .into(),
            );
        }
        if let Some(guard_err) = crate::hooks::check_swe_guardrails(
            "pc_run_command_queued",
            &json!({ "command": vcmd }),
        ) {
            return err_text(guard_err);
        }
        if is_session_tainted() {
            return err_text(
                "[CaMeL Taint Guard] `verify_cmd` bloqueado porque la sesión procesó contenido externo no confiable."
                    .into(),
            );
        }
        if subagent_profile != orchestrator_core::PermissionProfile::FullAutoBypass
            && std::env::var("COCKPIT_INTERACTIVE_APPROVAL").ok().as_deref() != Some("0")
        {
            let (risk, _) = crate::approvals::classify_command_risk(vcmd);
            if risk != crate::approvals::CommandRisk::Safe {
                let cwd_str = cwd.to_string_lossy().to_string();
                let dec = crate::approvals::request_and_wait_approval(
                    vcmd,
                    &cwd_str,
                    "Cockpit",
                    std::time::Duration::from_secs(90),
                );
                if !dec.is_allowed() {
                    return err_text(
                        "Action denied (`verify_cmd`): requires user approval in Edit mode.".into(),
                    );
                }
            }
        }
    }

    let engine_raw = args
        .get("engine")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("auto");
    let proxy = router::detect_live_proxy_url();

    let requested_model = args
        .get("model")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let pin_engine = std::env::var("COCKPIT_PIN_ENGINE").ok();
    let pin_model = std::env::var("COCKPIT_PIN_MODEL").ok();
    let inherits = requested_model.is_none() && pin_model.is_some() && pin_engine.as_deref()
        .is_some_and(|e| engine_raw.eq_ignore_ascii_case("auto") || engine_raw.eq_ignore_ascii_case(e));
    let engine_raw = if inherits { pin_engine.as_deref().unwrap_or(engine_raw) } else { engine_raw };
    let explicit_model = requested_model.or_else(|| if inherits { pin_model.as_deref() } else { None });
    let (kind, model, auto_reason) = if let Some(req_model) = explicit_model {
        // Explicit model (or short alias like `hydrogen`, `hydrogen-low`, `neon`, `opus`, `sol`)
        // ALWAYS has priority, even when engine == "auto".
        let (inferred_engine, expanded_model) = if inherits {
            // A pinned identifier is already resolved. Do not reinterpret it as a short alias.
            (engine_raw.to_owned(), req_model.to_owned())
        } else {
            resolve_delegate_model_alias(engine_raw, req_model)
        };
        match parse_delegate_target(&inferred_engine, Some(&expanded_model)) {
            Ok((k, m)) => {
                let normalized = if !inherits && k == orchestrator_core::AgentKind::Antigravity {
                    normalize_antigravity_delegate_model(&m, &models::load_discovered_models())
                } else {
                    m
                };
                let intent = router::classify_delegate_intent(task, read_only);
                let note = format!(
                    "Categoría: {} · Regla: modelo explícito solicitado ({normalized})",
                    intent.label_es()
                );
                (k, normalized, Some(note))
            }
            Err(e) => return err_text(e),
        }
    } else if engine_raw.eq_ignore_ascii_case("auto") {
        let mut tel = collect_live_telemetry_array_cached(proxy.as_deref());
        delegate_exec::filter_billing_cooled_telemetry(&mut tel);
        let bench = router::load_benchmarks();
        let disc = models::load_discovered_models();
        let Some((k, m, why)) = router::pick_auto_subagent_for(task, read_only, &tel, &bench, &disc) else { return err_text("No hay modelos disponibles con cuota sana y login activo.".into()); };
        (k, m, Some(why))
    } else {
        let disc = models::load_discovered_models();
        match parse_delegate_target(engine_raw, None) {
            Ok((k, fallback_model)) => {
                let m = models::resolve_live_engine_model(k, &disc, true)
                    .unwrap_or(fallback_model);
                let normalized = if k == orchestrator_core::AgentKind::Antigravity {
                    normalize_antigravity_delegate_model(&m, &disc)
                } else {
                    m
                };
                (k, normalized, None)
            }
            Err(e) => return err_text(e),
        }
    };

    let background = args.get("background").and_then(Value::as_bool).unwrap_or(false);
    let concise = args.get("concise").and_then(|v| v.as_bool()).unwrap_or(true);
    // Sync calls cap at 160s (20s below Antigravity's 180s MCP RPC cutoff) so partial/final
    // reports never vanish on `timed out after 3m0s`. Background calls run up to 1200s.
    let (default_timeout, max_timeout) = if background {
        (if read_only { 180 } else { 300 }, 1200)
    } else {
        (if read_only { 145 } else { 155 }, 160)
    };
    let timeout_secs = args
        .get("timeout_secs")
        .and_then(|v| v.as_u64())
        .unwrap_or(default_timeout)
        .clamp(15, max_timeout);

    let explicit_empty_bridges = args
        .get("bridges")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.is_empty());
    let allowed_bridges: Option<Vec<String>> = args
        .get("bridges")
        .and_then(Value::as_array)
        .map(|arr| {
            let mut out = Vec::new();
            for item in arr.iter().filter_map(Value::as_str) {
                let norm = bridges::normalize_bridge_id(item);
                if !norm.is_empty() && !out.contains(&norm) {
                    out.push(norm);
                }
            }
            out
        })
        .filter(|v| !v.is_empty());
    if !cfg!(test)
        && allowed_bridges
            .as_deref()
            .is_some_and(|list| list.iter().any(|b| b == "roblox-studio"))
        && !bridges::is_roblox_studio_running()
    {
        return err_text(
            "Roblox Studio está cerrado (StudioMCP offline). Abre el .rbxlx en Roblox Studio antes de delegar con `bridges: [\"roblox-studio\"]`, o delega con `lean: true` / `bridges: []` si solo trabajarás archivos en disco."
                .into(),
        );
    }

    let mode = match subagent_profile {
        orchestrator_core::PermissionProfile::SafeReadOnly => "Solo lectura",
        orchestrator_core::PermissionProfile::AcceptEdits => "Edición",
        orchestrator_core::PermissionProfile::FullAutoBypass => "Acceso total",
    };
    let scope = if scoped.is_some() { " · proyecto activo" } else { "" };
    let bridge_tag = allowed_bridges
        .as_deref()
        .map(|b| format!(" · bridges: {}", b.join(",")))
        .unwrap_or_default();
    let format = match (concise, read_only) {
        (true, true) => " Si no se indica un formato, responde breve.",
        (true, false) => " Resume archivos, pruebas y bloqueos.",
        _ => "",
    };
    let explicit_isolate = args.get("isolate_worktree").and_then(Value::as_bool);
    let repo_root_opt = if !read_only {
        crate::worktree::is_git_repo(&cwd)
    } else {
        None
    };
    let parent_run_env = std::env::var("COCKPIT_RUN_ID").ok();
    let active_now = if !read_only && explicit_isolate.is_none() && repo_root_opt.is_some() {
        crate::coordination::active_sessions()
    } else {
        Vec::new()
    };
    let isolate_worktree = should_auto_isolate_worktree(
        read_only,
        explicit_isolate,
        repo_root_opt.as_deref(),
        parent_run_env.as_deref(),
        &active_now,
    );
    let auto_isolated = isolate_worktree && explicit_isolate.is_none();
    let mut active_worktree: Option<crate::worktree::WorktreeInfo> = None;
    let exec_cwd = if isolate_worktree {
        if let Some(repo_root) = repo_root_opt {
            match crate::worktree::create_worktree(&repo_root, task) {
                Ok(info) => {
                    let wt_path = info.worktree_path.clone();
                    active_worktree = Some(info);
                    wt_path
                }
                Err(e) if !auto_isolated => {
                    return err_text(format!("Cannot create isolated worktree: {e}"));
                }
                Err(_) => cwd.clone(),
            }
        } else {
            cwd.clone()
        }
    } else {
        cwd.clone()
    };

    let ro_fs_hint = if read_only {
        if crate::mcp_server::is_codemode_active() {
            if kind == orchestrator_core::AgentKind::Antigravity {
                " Para archivos usa call_mcp_tool(ServerName:\"cockpit\", ToolName:\"cockpit_execute\", Arguments:{tool:\"fs_fast_context\"|\"fs_read_range\"|\"fs_search\"|\"fs_tree\", args:{...}}) (no uses read_file ni ejecutes comandos)."
            } else {
                " Para archivos usa read_file o cockpit_execute(tool:\"fs_fast_context\"|\"fs_read_range\"|\"fs_search\"|\"fs_tree\", args:{...}). No ejecutes comandos."
            }
        } else {
            " Para archivos usa solo read_file o fs_tree/fs_search/fs_fast_context/fs_read_range de Cockpit. No ejecutes comandos."
        }
    } else {
        ""
    };
    let final_task = format!(
        "[{mode}{scope}{bridge_tag}]{format}{ro_fs_hint} Si te bloquea un error o falta de acceso, empieza la respuesta final con [COCKPIT_BLOCKED] y explica la causa.\n\n{}",
        task.trim()
    );
    let mut spec = orchestrator_core::AgentLaunchSpec::new(kind, final_task, exec_cwd);
    // Avoid auto-expanding 3–5KB built-in skill bodies on delegated subagent briefs unless explicitly requested.
    spec.skills_expanded = !args
        .get("expand_skills")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    spec.lean_mcp = if explicit_empty_bridges {
        true
    } else if allowed_bridges.is_some() {
        false
    } else {
        args.get("lean").and_then(Value::as_bool).unwrap_or_else(|| {
            !agent_runner::prompt_or_workspace_needs_optional_bridges(task, &spec.working_dir)
        })
    };
    spec.allowed_bridges = allowed_bridges;
    spec.model = Some(model.clone());
    let delegate_task_class = router::classify_prompt(task, false);
    let delegate_intent = router::classify_delegate_intent(task, read_only);
    let pin_effort = std::env::var("COCKPIT_PIN_EFFORT").ok();
    let effort_policy = std::env::var("COCKPIT_SUBAGENT_EFFORT_POLICY")
        .ok()
        .and_then(|v| crate::app_settings::normalize_subagent_effort_policy(&v))
        .map(str::to_owned)
        .unwrap_or_else(|| crate::app_settings::load_snapshot().subagent_effort_policy);
    spec.effort = resolve_subagent_effort(
        args.get("effort").and_then(Value::as_str),
        &effort_policy,
        pin_model.as_deref(),
        model.as_str(),
        pin_effort.as_deref(),
        task,
        read_only,
        delegate_intent,
        delegate_task_class,
    );
    if let Ok(parent) = std::env::var("COCKPIT_RUN_ID") { spec.env.push(("COCKPIT_PARENT_RUN".into(), parent)); }
    spec.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));
    spec.env.push(("COCKPIT_SUBAGENT_TASK".into(), task.trim().to_string()));
    if let Ok(thread) = std::env::var("COCKPIT_THREAD_ID") { spec.env.push(("COCKPIT_THREAD_ID".into(), thread)); }
    if let Some(wt) = &active_worktree
        && let Some(target_dir) = &wt.shared_cargo_target
    {
        spec.env.push(("CARGO_TARGET_DIR".into(), target_dir.to_string_lossy().into_owned()));
    }
    spec.permission_profile = subagent_profile;
    spec.pc_control = false;
    spec.proxy_url = proxy;

    let cascade_enabled = explicit_model.is_none() && args.get("effort").is_none()
        && engine_raw.eq_ignore_ascii_case("auto")
        && args
            .get("cascade")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| std::env::var("COCKPIT_RLM_CASCADE").as_deref() == Ok("1"));

    let run_params = DelegateRunParams {
        spec,
        kind,
        model: model.clone(),
        auto_reason,
        read_only,
        timeout_secs,
        background,
        task_text: task.to_string(),
        delegate_task_class,
        cascade_enabled,
        verify_cmd,
        active_worktree,
    };

    if background {
        let short_id: String = orchestrator_core::AgentId::new().short().chars().take(8).collect();
        let task_id = format!("bg-{short_id}");
        let run_id_str = run_params.spec.id.to_string();
        let initial_job = BackgroundDelegateJob {
            task_id: task_id.clone(),
            status: "running".into(),
            engine: kind.display_name().to_string(),
            model: model.clone(),
            mode: if read_only { "solo lectura".into() } else { "edición".into() },
            working_dir: cwd.to_string_lossy().to_string(),
            task_preview: task.trim().chars().take(140).collect(),
            started_at_utc: chrono::Utc::now().timestamp(),
            finished_at_utc: None,
            elapsed_ms: None,
            timeout_secs,
            ok: None,
            report: None,
            modified_files: Vec::new(),
            analyzed_files: Vec::new(),
            tool_steps: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            owner_pid: Some(std::process::id()),
            run_id: Some(run_id_str.clone()),
        };
        save_bg_delegate_job(&initial_job);
        let mut job_bg = initial_job.clone();
        std::thread::spawn(move || {
            let outcome = execute_delegate_run(run_params);
            job_bg.status = if outcome.ok {
                "completed".into()
            } else if outcome.timed_out {
                "timed_out".into()
            } else {
                "error".into()
            };
            job_bg.finished_at_utc = Some(chrono::Utc::now().timestamp());
            job_bg.elapsed_ms = Some(outcome.elapsed_ms);
            job_bg.ok = Some(outcome.ok);
            job_bg.report = Some(outcome.report);
            job_bg.modified_files = outcome.modified_files;
            job_bg.analyzed_files = outcome.analyzed_files;
            job_bg.tool_steps = outcome.tool_steps;
            job_bg.input_tokens = outcome.input_tokens;
            job_bg.output_tokens = outcome.output_tokens;
            save_bg_delegate_job(&job_bg);
        });
        return ok_text(
            json!({
                "ok": true,
                "background": true,
                "task_id": task_id,
                "run_id": run_id_str,
                "status": "running",
                "engine": initial_job.engine,
                "model": initial_job.model,
                "mode": initial_job.mode,
                "timeout_secs": timeout_secs,
                "hint": format!("Consulta progreso/resultado con cockpit_tasks(action:'get', id:'{}') o cockpit_tasks(action:'delegate_status', id:'{}', wait_secs:30).", initial_job.task_id, initial_job.task_id),
            })
            .to_string(),
        );
    }

    let outcome = execute_delegate_run(run_params);
    if outcome.ok {
        ok_text(outcome.report)
    } else {
        err_text(outcome.report)
    }
}

pub(super) fn handle_benchmark_models(args: &Value, depth: u32) -> Value {
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("status");
    let proxy = router::detect_live_proxy_url();

    if action == "traces" {
        let traces = crate::telemetry::load_trajectory_traces();
        let report = crate::telemetry::analyze_behavioral_fingerprints(&traces);
        return ok_text(serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
    }
    if action == "audit_sessions" {
        let limit = args
            .get("limit")
            .and_then(Value::as_u64)
            .unwrap_or(10) as usize;
        let since = args
            .get("since")
            .and_then(Value::as_str)
            .and_then(router::parse_timestamp_secs);
        let before_since = args
            .get("before_since")
            .and_then(Value::as_str)
            .and_then(router::parse_timestamp_secs);
        let after_since = args
            .get("after_since")
            .and_then(Value::as_str)
            .and_then(router::parse_timestamp_secs);
        let format = args
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or("tsv");
        let report = router::audit_local_sessions(&router::SessionAuditOptions {
            limit,
            since_epoch_secs: since,
            before_since_epoch_secs: before_since,
            after_since_epoch_secs: after_since,
            custom_roots: None,
        });
        if format.eq_ignore_ascii_case("json") {
            return ok_text(serde_json::to_string(&report).unwrap_or_else(|_| "{}".into()));
        }
        return ok_text(router::format_audit_report_tsv(&report));
    }
    if action == "run" {
        if depth > 0 {
            return err_text("Benchmark run blocked in nested subagent (COCKPIT_DELEGATE_DEPTH > 0).".into());
        }
        let custom_targets: Vec<(orchestrator_core::AgentKind, String, String)> = args
            .get("models")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .filter_map(|s| {
                        let (eng, mod_id) = s.split_once('/')?;
                        let (kind, model) = parse_delegate_target(eng, Some(mod_id)).ok()?;
                        Some((kind, model.clone(), model))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let targets = if !custom_targets.is_empty() {
            custom_targets
        } else {
            let disc = models::load_discovered_models();
            let mut dynamic: Vec<(orchestrator_core::AgentKind, String, String)> = Vec::new();
            let mut push_unique = |kind: orchestrator_core::AgentKind, id: String, label: String| {
                if !dynamic
                    .iter()
                    .any(|(k, existing, _)| *k == kind && existing.eq_ignore_ascii_case(&id))
                {
                    dynamic.push((kind, id, label));
                }
            };
            for (kind, fast, fallback) in [
                (orchestrator_core::AgentKind::OpenCode, true, "opencode/deepseek-v4.1-flash-free"),
                (orchestrator_core::AgentKind::Antigravity, true, "gemini-4-hydrogen-medium"),
                (orchestrator_core::AgentKind::Antigravity, false, "gemini-4-neon-medium"),
                (orchestrator_core::AgentKind::CodexCli, false, "gpt-6.2-sol"),
                (orchestrator_core::AgentKind::ClaudeCode, true, "claude-haiku-5-5"),
            ] {
                let id = models::resolve_live_engine_model(kind, &disc, fast)
                    .unwrap_or_else(|| fallback.to_string());
                let label = disc
                    .iter()
                    .find(|dm| {
                        dm.kind == kind
                            && (dm.id.eq_ignore_ascii_case(&id)
                                || models::concrete_cli_model_id(dm, Some("medium"))
                                    .eq_ignore_ascii_case(&id))
                    })
                    .map(|dm| dm.label.clone())
                    .unwrap_or_else(|| id.clone());
                push_unique(kind, id, label);
            }
            dynamic
        };
        let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
        let outcomes = router::run_live_benchmark_suite(targets, cwd, 30, proxy.clone());
        return ok_text(
            serde_json::to_string(&json!({
                "benchmark_outcomes": outcomes,
                "benchmarks_file": router::benchmarks_path().display().to_string(),
            }))
            .unwrap_or_default(),
        );
    }

    let tel = if args.get("include_live_usage").and_then(Value::as_bool).unwrap_or(true) {
        collect_live_telemetry_array_cached(proxy.as_deref())
    } else {
        [None, None, None, None]
    };
    let bench = router::load_benchmarks();
    let disc = models::load_discovered_models();
    let ranking = router::recommend_subagent_matrix(&tel, &bench, &disc);
    let empirical: Vec<&router::ModelBenchmarkEntry> = bench
        .entries
        .values()
        .filter(|e| e.is_empirical)
        .collect();
    ok_text(
        serde_json::to_string(&json!({
            "subagent_budget_ranking": ranking,
            "empirical_models": empirical,
            "discovered_models_count": disc.len(),
        }))
        .unwrap_or_default(),
    )
}

