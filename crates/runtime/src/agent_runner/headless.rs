//! Lanzamiento headless asíncrono de agentes mediante tuberías Tokio sin ventanas de consola.
// cockpit-size: Async headless spawn, stdout/stderr streaming, job/PGID cleanup, and env setup share tight lifecycle ownership.

use std::process::Stdio;

use anyhow::Result;
use chrono::Utc;
use flume::Sender;
use orchestrator_core::{
    AgentEvent, AgentKind, AgentLaunchSpec, AgentStatus, AnsiParser, PermissionProfile,
    RuntimeEvent, StreamChannel, agent::StreamParseState,
};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

#[cfg(target_os = "windows")]
use super::proxy::CREATE_NO_WINDOW;
use super::proxy::{AgentInputCommand, RunningAgent, inherited_proxy_value, proxy_changes};
use super::pty::emit_normalized_line;
use super::resolve_cli::ensure_cli_installed;
use super::stream_meta::terminal_headless_result_ok;

/// Lanza un agente headless (`Claude Code`, `Codex CLI`, `Antigravity` u `OpenCode`)
/// con `stdin` cerrado (`Stdio::null()`), consola oculta en Windows y streaming NDJSON asíncrono.
pub fn spawn_agent_headless(
    spec: AgentLaunchSpec,
    event_tx: Sender<RuntimeEvent>,
) -> Result<RunningAgent> {
    ensure_cli_installed(spec.kind)?;

    let agent_id = spec.id;
    let kind = spec.kind;
    let hook_work_dir = spec.working_dir.clone();
    let kind_tag = format!("{kind:?}").to_ascii_lowercase();
    if hook_work_dir.join(".cockpit").join("hooks.json").is_file() {
        let start_out = crate::hooks::run_lifecycle_hooks(
            &hook_work_dir,
            crate::hooks::HookEvent::SessionStart,
            &kind_tag,
            &serde_json::json!({
                "agent_id": agent_id.to_string(),
                "engine": kind_tag,
                "model": spec.model,
            }),
        );
        if let Some(blocked) = start_out.blocked {
            anyhow::bail!("{blocked}");
        }
        if let Some(note) = start_out.format_notes() {
            let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::ToolActivity {
                agent_id,
                tool_name: "hooks".into(),
                summary: note,
                timestamp: Utc::now(),
            }));
        }
    }
    let (input_tx, mut input_rx) = mpsc::channel::<AgentInputCommand>(32);

    let (program, args, display_cmd, gate_env) =
        super::invocation::build_headless_invocation_with_gate(&spec)?;
    if kind == AgentKind::Antigravity {
        crate::bridges::sanitize_antigravity_mcp_config();
    }
    info!(%agent_id, ?kind, cmd = %display_cmd, "Launching headless agent via Tokio pipe");

    #[cfg(windows)]
    let (spawn_program, spawn_args) =
        if let Some(shim) = crate::bridges::agent_hidden_exec_shim() {
            crate::bridges::wrap_windows_stdio_hidden(&program, &args, &shim)
                .unwrap_or_else(|| (program.clone(), args.clone()))
        } else {
            (program.clone(), args.clone())
        };
    #[cfg(not(windows))]
    let (spawn_program, spawn_args) = (program.clone(), args.clone());

    let mut cmd = Command::new(&spawn_program);
    cmd.args(&spawn_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);

    configure_headless_env(&mut cmd, &spec, &program, &gate_env);

    let thread_id_for_cp = spec
        .env
        .iter()
        .find(|(k, _)| k == "COCKPIT_THREAD_ID")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let skip_checkpoint = spec.permission_profile
        == orchestrator_core::PermissionProfile::SafeReadOnly
        || super::nested(&spec);
    let checkpoint = if skip_checkpoint {
        None
    } else {
        let cp_task_class =
            crate::router::classify_prompt(&spec.prompt, !spec.attachments.is_empty());
        match crate::checkpoints::begin_with_meta(
            &spec.working_dir,
            &spec.id.to_string(),
            &thread_id_for_cp,
            Some(spec.kind),
            spec.model.clone(),
            Some(cp_task_class),
        ) {
            Ok(cp) => Some(cp),
            Err(e) => {
                tracing::debug!("Sin checkpoint Git: {e}");
                None
            }
        }
    };
    let mut ignored_consoles = if cfg!(target_os = "windows") {
        crate::pc_control::snapshot_visible_console_hwnds()
    } else {
        std::collections::HashSet::new()
    };
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(first_err) if cfg!(target_os = "windows") && first_err.raw_os_error() == Some(32) => {
            std::thread::sleep(std::time::Duration::from_millis(250));
            cmd.spawn().map_err(|e| {
                let short_cmd: String = display_cmd.chars().take(120).collect();
                anyhow::anyhow!("Failed to spawn `{program}`: {e} (cmd: `{short_cmd}`)")
            })?
        }
        Err(e) => {
            let short_cmd: String = display_cmd.chars().take(120).collect();
            return Err(anyhow::anyhow!(
                "Failed to spawn `{program}`: {e} (cmd: `{short_cmd}`)"
            ));
        }
    };

    #[cfg(windows)]
    let job_guard = child
        .raw_handle()
        .and_then(crate::bridges::run_exec_hidden::attach_kill_on_close_job_raw_handle);
    #[cfg(windows)]
    let child_handle = child.raw_handle().and_then(|handle| {
        // SAFETY: Tokio still owns the process handle at this point.
        unsafe { std::os::windows::io::BorrowedHandle::borrow_raw(handle) }
            .try_clone_to_owned()
            .ok()
    });
    let child_pid = child.id().unwrap_or(0);
    let pgid_guard = (child_pid != 0).then(|| crate::resource_guard::ActiveAgentPgidGuard::new(child_pid));
    crate::coordination::begin_with_pid(
        &spec,
        if child_pid != 0 {
            child_pid
        } else {
            std::process::id()
        },
    );
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::Spawned {
        agent_id,
        name: spec.name.clone(),
        kind,
        working_dir: spec.working_dir.clone(),
        command_line: display_cmd,
        timestamp: Utc::now(),
    }));
    let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::StatusChanged {
        agent_id,
        status: AgentStatus::Thinking,
        reason: Some("Running headless…".into()),
        timestamp: Utc::now(),
    }));

    let (terminal_tx, mut terminal_rx) = tokio::sync::oneshot::channel::<bool>();
    let stdout_task = stdout.map(|out| {
        let tx = event_tx.clone();
        let kill_tx = input_tx.clone();
        let mut terminal_tx = Some(terminal_tx);
        tokio::spawn(async move {
            let mut parse_state = StreamParseState::default();
            let mut stream_guards = super::pty::StreamLoopGuards::new();
            let mut lines = BufReader::with_capacity(64 * 1024, out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let cleaned = if AnsiParser::contains_ansi_or_cr(&line) {
                    std::borrow::Cow::Owned(AnsiParser::strip_ansi(&line))
                } else {
                    std::borrow::Cow::Borrowed(line.as_str())
                };
                let term_ok = terminal_headless_result_ok(kind, &cleaned);
                let tripped = super::pty::emit_normalized_line_with_guards(
                    agent_id,
                    kind,
                    StreamChannel::Stdout,
                    &line,
                    &cleaned,
                    &mut parse_state,
                    &tx,
                    Some(&mut stream_guards),
                );
                if let Some(reason) = tripped {
                    let _ = tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                        agent_id,
                        message: format!("[LoopGuard] {reason} — turno detenido para evitar quema de tokens."),
                        timestamp: Utc::now(),
                    }));
                    let _ = kill_tx.send(AgentInputCommand::Kill).await;
                    break;
                }
                if let Some(ok) = term_ok {
                    if let Some(done_tx) = terminal_tx.take() {
                        let _ = done_tx.send(ok);
                    }
                    break;
                }
            }
        })
    });

    let stderr_task = stderr.map(|err| {
        let tx = event_tx.clone();
        let kill_tx = input_tx.clone();
        tokio::spawn(async move {
            let mut parse_state = StreamParseState::default();
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let fatal_limit = kind == AgentKind::OpenCode
                    && line.contains("level=ERROR")
                    && (line.contains("Free usage limit reached")
                        || line.contains("Request too large for model")
                        || line.contains("rate_limit_exceeded")
                        || line.contains("api_key_expired")
                        || line.contains("Invalid or expired API key")
                        || line.contains("Access denied. Please check your network settings"));
                emit_normalized_line(
                    agent_id,
                    kind,
                    StreamChannel::Stderr,
                    &line,
                    &mut parse_state,
                    &tx,
                );
                if fatal_limit {
                    let _ = kill_tx.send(AgentInputCommand::Kill).await;
                    break;
                }
            }
        })
    });

    let wait_tx = event_tx;
    tokio::spawn(async move {
        // Keep the RAII PGID guard alive for the entire lifecycle task so even task abort/app quit
        // deterministically reaps the agent and all MCP children (-PGID).
        let _pgid_guard = pgid_guard;
        let agent_id_str = agent_id.to_string();
        let mut hb_tick = tokio::time::interval(std::time::Duration::from_secs(2));
        const HIDE_BACKOFF_MS: [u64; 4] = [50, 150, 350, 600];
        let mut hide_child_consoles = cfg!(target_os = "windows") && child_pid != 0;
        let mut hide_step: usize = 0;
        let mut hide_deadline = tokio::time::Instant::now()
            + std::time::Duration::from_millis(HIDE_BACKOFF_MS[0]);
        #[cfg(windows)]
        let reap_child_tree = move |root_handle_live: bool| {
            // Tokio releases its process handle on wait. A duplicate keeps the Windows
            // PID reserved while taskkill looks up any remaining descendants.
            if (root_handle_live || child_handle.is_some()) && child_pid != 0 {
                crate::resource_guard::reap_agent_pgid(child_pid);
            }
            drop(job_guard);
        };
        #[cfg(not(windows))]
        let reap_child_tree = |_root_handle_live: bool| {
            if child_pid != 0 {
                // Reap entire descendant tree + process group (-PGID) with TERM -> KILL fallback
                // so lingering MCP servers (node/python/scarlet-engine) can never orphan in RAM.
                crate::resource_guard::reap_agent_pgid(child_pid);
            }
        };
        let mut terminal_rx_done = stdout_task.is_none();
        let mut post_result_ok: Option<bool> = None;
        let mut post_result_deadline: Option<tokio::time::Instant> = None;
        loop {
            tokio::select! {
                _ = hb_tick.tick() => { crate::coordination::heartbeat(&agent_id_str); }
                _ = tokio::time::sleep_until(hide_deadline), if hide_child_consoles => {
                    let _ = crate::pc_control::hide_new_console_windows_for_roots(
                        &[child_pid],
                        &mut ignored_consoles,
                    );
                    hide_step += 1;
                    if hide_step < HIDE_BACKOFF_MS.len() {
                        hide_deadline = tokio::time::Instant::now()
                            + std::time::Duration::from_millis(HIDE_BACKOFF_MS[hide_step]);
                    } else {
                        hide_child_consoles = false;
                    }
                }
                res = &mut terminal_rx, if !terminal_rx_done => {
                    terminal_rx_done = true;
                    if let Ok(ok) = res {
                        post_result_ok = Some(ok);
                        post_result_deadline = Some(
                            tokio::time::Instant::now()
                                + std::time::Duration::from_millis(post_result_grace_ms(kind)),
                        );
                    }
                }
                _ = async {
                    if let Some(dl) = post_result_deadline {
                        tokio::time::sleep_until(dl).await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                }, if post_result_deadline.is_some() => {
                    reap_child_tree(child.id().is_some());
                    let _ = child.kill().await;
                    let _ = tokio::time::timeout(std::time::Duration::from_millis(500), child.wait()).await;
                    let _ = tokio::time::timeout(std::time::Duration::from_millis(500), async {
                        for reader in [stdout_task, stderr_task].into_iter().flatten() {
                            let _ = reader.await;
                        }
                    }).await;
                    if let Some(cp) = checkpoint.clone() {
                        match tokio::time::timeout(
                            std::time::Duration::from_secs(5),
                            tokio::task::spawn_blocking(move || crate::checkpoints::finish(cp)),
                        )
                        .await
                        {
                            Ok(Ok(Err(e))) => warn!(%e, "Checkpoint final no disponible"),
                            Err(_) => warn!("Checkpoint final excedió timeout (5s)"),
                            _ => {}
                        }
                    }
                    let ok = post_result_ok.unwrap_or(true);
                    let finish_id = agent_id.to_string();
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::coordination::finish(&finish_id, ok);
                    })
                    .await;
                    let code = Some(if ok { 0 } else { 1 });
                    if hook_work_dir.join(".cockpit").join("hooks.json").is_file() {
                        let stop_dir = hook_work_dir.clone();
                        let stop_tag = kind_tag.clone();
                        let stop_id = agent_id.to_string();
                        tokio::task::spawn_blocking(move || {
                            let _ = crate::hooks::run_lifecycle_hooks(
                                &stop_dir,
                                crate::hooks::HookEvent::Stop,
                                &stop_tag,
                                &serde_json::json!({ "agent_id": stop_id, "ok": ok, "exit_code": code }),
                            );
                        });
                    }
                    let final_status = if ok { AgentStatus::Completed } else { AgentStatus::Error };
                    let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::StatusChanged {
                        agent_id,
                        status: final_status,
                        reason: Some("Completed (cleaned up lingering MCP child)".into()),
                        timestamp: Utc::now(),
                    }));
                    let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::Completed {
                        agent_id,
                        exit_code: code,
                        timestamp: Utc::now(),
                    }));
                    break;
                }
                cmd = input_rx.recv() => {
                    if matches!(cmd, Some(AgentInputCommand::Interrupt)) {
                        reap_child_tree(child.id().is_some());
                        let _ = child.kill().await;
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
                            for reader in [stdout_task, stderr_task].into_iter().flatten() {
                                let _ = reader.await;
                            }
                        }).await;
                        if let Some(cp) = checkpoint {
                            match tokio::time::timeout(
                                std::time::Duration::from_secs(5),
                                tokio::task::spawn_blocking(move || crate::checkpoints::finish(cp)),
                            )
                            .await
                            {
                                Ok(Ok(Err(e))) => warn!(%e, "Checkpoint final no disponible"),
                                Err(_) => warn!("Checkpoint final excedió timeout (5s)"),
                                _ => {}
                            }
                        }
                        let finish_id = agent_id.to_string();
                        let _ = tokio::task::spawn_blocking(move || {
                            crate::coordination::finish(&finish_id, false);
                        })
                        .await;
                        let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::Completed {
                            agent_id,
                            exit_code: None,
                            timestamp: Utc::now(),
                        }));
                        break;
                    }
                    if let Some(AgentInputCommand::Kill) = cmd {
                        reap_child_tree(child.id().is_some());
                        let _ = child.kill().await;
                        let finish_id = agent_id.to_string();
                        let _ = tokio::task::spawn_blocking(move || {
                            crate::coordination::finish(&finish_id, false);
                        })
                        .await;
                        break;
                    }
                }
                status = child.wait() => {
                    reap_child_tree(child.id().is_some());
                    match status {
                        Ok(exit) => {
                            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
                                for reader in [stdout_task, stderr_task].into_iter().flatten() {
                                    let _ = reader.await;
                                }
                            }).await;
                            if let Some(cp) = checkpoint.clone() {
                                match tokio::time::timeout(
                                    std::time::Duration::from_secs(5),
                                    tokio::task::spawn_blocking(move || crate::checkpoints::finish(cp)),
                                )
                                .await
                                {
                                    Ok(Ok(Err(e))) => warn!(%e, "Checkpoint final no disponible"),
                                    Err(_) => warn!("Checkpoint final excedió timeout (5s)"),
                                    _ => {}
                                }
                            }
                            let finish_id = agent_id.to_string();
                            let ok = exit.success();
                            let _ = tokio::task::spawn_blocking(move || {
                                crate::coordination::finish(&finish_id, ok);
                            })
                            .await;
                            let code = exit.code();
                            if hook_work_dir.join(".cockpit").join("hooks.json").is_file() {
                                let stop_dir = hook_work_dir.clone();
                                let stop_tag = kind_tag.clone();
                                let stop_id = agent_id.to_string();
                                let ok = exit.success();
                                tokio::task::spawn_blocking(move || {
                                    let _ = crate::hooks::run_lifecycle_hooks(
                                        &stop_dir,
                                        crate::hooks::HookEvent::Stop,
                                        &stop_tag,
                                        &serde_json::json!({ "agent_id": stop_id, "ok": ok, "exit_code": code }),
                                    );
                                });
                            }
                            let final_status = if exit.success() {
                                AgentStatus::Completed
                            } else {
                                AgentStatus::Error
                            };
                            let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::StatusChanged {
                                agent_id,
                                status: final_status,
                                reason: Some(format!("Exited with code {:?}", code)),
                                timestamp: Utc::now(),
                            }));
                            let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::Completed {
                                agent_id,
                                exit_code: code,
                                timestamp: Utc::now(),
                            }));
                        }
                        Err(err) => {
                            error!(%agent_id, %err, "Failed waiting on headless agent");
                            let _ = wait_tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                                agent_id,
                                message: format!("Process wait error: {err}"),
                                timestamp: Utc::now(),
                            }));
                        }
                    }
                    break;
                }
            }
        }
    });

    Ok(RunningAgent {
        id: agent_id,
        kind,
        input_tx,
    })
}

fn post_result_grace_ms(kind: AgentKind) -> u64 {
    if kind == AgentKind::Antigravity {
        2_500
    } else {
        500
    }
}

fn configure_headless_env(
    cmd: &mut Command,
    spec: &AgentLaunchSpec,
    real_program: &str,
    gate_env: &[(&'static str, String)],
) {
    if spec.working_dir.exists() {
        cmd.current_dir(&spec.working_dir);
    }
    cmd.env("NO_COLOR", "1");
    cmd.env("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS", "1");
    cmd.env("COCKPIT_RUN_ID", spec.id.to_string());
    let is_subagent = super::nested(spec);
    if is_subagent {
        cmd.env_remove("COCKPIT_DEDUP_SCOPE");
    } else {
        let dedup_scope = super::stable_dedup_scope(spec)
            .unwrap_or_else(|| format!("turn:{}", spec.id));
        cmd.env("COCKPIT_DEDUP_SCOPE", dedup_scope);
    }
    let remote = spec.env.iter().any(|(key, _)| key == "COCKPIT_REMOTE_RUN");
    if spec.kind == AgentKind::OpenCode {
        let servers = if remote {
            Vec::new()
        } else {
            super::turn_servers(spec, spec.lean_mcp)
        };
        let mut cfg: serde_json::Value = if servers.is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&crate::bridges::servers_to_opencode_json(&servers))
                .unwrap_or_else(|_| serde_json::json!({}))
        };
        match spec.permission_profile {
            PermissionProfile::SafeReadOnly => {
                cfg["permission"] = serde_json::json!({
                    "edit": "deny",
                    "bash": "deny",
                    "cockpit_*": "allow"
                });
            }
            PermissionProfile::AcceptEdits => {
                cfg["permission"] = serde_json::json!({
                    "edit": "allow",
                    "cockpit_*": "allow",
                    "bash": {
                        "*": "allow",
                        "rm -rf*": "deny",
                        "rm -fr*": "deny",
                        "sudo *": "deny",
                        "git push --force*": "deny",
                        "git push -f*": "deny",
                        "git reset --hard*": "deny",
                        "git clean -f*": "deny",
                        "chmod 777*": "deny"
                    }
                });
            }
            PermissionProfile::FullAutoBypass => {}
        }
        super::apply_opencode_policy(&mut cfg, spec);
        if cfg.as_object().is_some_and(|o| !o.is_empty()) {
            cmd.env("OPENCODE_CONFIG_CONTENT", cfg.to_string());
        }
    }
    for (k, v) in crate::colab_runner::active_llm_env_for_model(spec.kind, spec.model.as_deref()) {
        cmd.env(k, v);
    }
    let access_env_vars = super::access_env(spec);
    for (k, v) in &spec.env {
        // Keep the generated per-turn policy authoritative on all platforms.
        if access_env_vars.iter().any(|(key, _)| k.eq_ignore_ascii_case(key)) {
            continue;
        }
        if is_subagent && k.eq_ignore_ascii_case("COCKPIT_DEDUP_SCOPE") {
            continue;
        }
        if spec.kind == AgentKind::OpenCode && k == "OPENCODE_CONFIG_CONTENT"
        {
            continue;
        }
        cmd.env(k, v);
    }
    cmd.envs(access_env_vars);
    for &key in crate::bridges::mcp_gate::GATE_ENV_KEYS {
        cmd.env_remove(key);
    }
    for (key, value) in gate_env {
        cmd.env(key, value);
    }
    for &key in super::COORD_KEYS {
        cmd.env_remove(key);
    }
    for (key, value) in super::coordinator_env(spec) {
        cmd.env(key, value);
    }
    if spec.kind == AgentKind::ClaudeCode && super::scoped_turn(spec) && !super::coordinator_enabled(spec) {
        cmd.env("CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS", "0");
    }
    let base_path = spec
        .env
        .iter()
        .rev()
        .find(|(k, _)| {
            if cfg!(windows) {
                k.eq_ignore_ascii_case("PATH")
            } else {
                k == "PATH"
            }
        })
        .map(|(_, v)| std::ffi::OsString::from(v))
        .or_else(|| std::env::var_os("PATH"));
    let augmented_path = super::resolve_cli::augment_child_path(base_path.as_deref(), real_program);
    if let Some(shimmed_path) = crate::cli_filter::prepend_cli_shims_to_path(augmented_path.as_deref()) {
        cmd.env("PATH", shimmed_path);
    } else if let Some(p) = augmented_path {
        cmd.env("PATH", p);
    }
    for (key, value) in proxy_changes(spec, |key| inherited_proxy_value(spec, key)) {
        if let Some(value) = value {
            cmd.env(key, value);
        } else {
            cmd.env_remove(key);
        }
    }
    if std::env::var_os("RUSTC_WRAPPER").is_none()
        && let Some(sccache) = crate::offload::detect_sccache_path()
    {
        cmd.env("RUSTC_WRAPPER", sccache);
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(test)]
mod headless_unit_tests {
    use super::*;

    #[test]
    fn agy_post_result_grace_is_2500ms_and_thread_dedup_scope_is_stable_t1_to_t2() {
        assert_eq!(post_result_grace_ms(AgentKind::Antigravity), 2_500);
        assert_eq!(post_result_grace_ms(AgentKind::ClaudeCode), 500);

        let mut t1 = AgentLaunchSpec::new(AgentKind::ClaudeCode, "hi", std::path::PathBuf::from("."));
        t1.env.push(("COCKPIT_THREAD_ID".into(), "thr-42".into()));
        let scope1 = crate::agent_runner::stable_dedup_scope(&t1).expect("t1 scope");
        assert_eq!(scope1, "ClaudeCode:thread:thr-42:e0");
        assert!(!scope1.starts_with("turn:"));

        let mut t2 = t1.clone();
        t2.resume_id = Some("ses-xyz".into());
        let scope2 = crate::agent_runner::stable_dedup_scope(&t2).expect("t2 scope");
        assert_eq!(scope1, scope2, "T1 and T2 in same thread must share COCKPIT_DEDUP_SCOPE");

        let bridge = crate::agent_runner::bridge_env(&t1);
        assert!(bridge.iter().any(|(k, v)| k == "COCKPIT_DEDUP_SCOPE" && v == &scope1));
    }
}
