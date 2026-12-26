//! Ejecutor síncrono de subagentes delegados con admisión de recursos, cola exclusiva y timeout.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use orchestrator_core::{AgentKind, AgentLaunchSpec, PermissionProfile};

use super::delegated_capture::{
    OutCapture, finalize_delegated_result, spawn_stderr_capture, spawn_stdout_capture,
};
use super::invocation::build_headless_invocation;
#[cfg(target_os = "windows")]
use super::proxy::CREATE_NO_WINDOW;
use super::proxy::{DelegatedResult, inherited_proxy_value, proxy_changes};
use super::resolve_cli::ensure_cli_installed;
use super::worktree_diff::snapshot_worktree;

pub(super) const RESULT_PENDING: u8 = 0;
pub(super) const RESULT_OK: u8 = 1;
pub(super) const RESULT_ERR: u8 = 2;
const POST_RESULT_GRACE: std::time::Duration = std::time::Duration::from_millis(2500);

const ACTIVITY_IDLE_CUTOFF_MS: u64 = 30_000;
const SYNC_DELEGATE_MAX_SECS: u64 = 160;
const MIN_DELEGATE_EXEC_SECS: u64 = 15;

/// Computes `(clamped_timeout_secs, activity_grace_secs)` after deducting permit wait time
/// on synchronous delegates (`timeout_secs <= 160`) so total RPC wall time stays <= 160s.
pub(super) fn effective_delegate_timeout_secs(timeout_secs: u64, waited_ms: u64) -> (u64, u64) {
    let base = timeout_secs.clamp(MIN_DELEGATE_EXEC_SECS, 1200);
    if base <= SYNC_DELEGATE_MAX_SECS {
        let waited_secs = waited_ms.div_ceil(1000);
        let remaining = base.saturating_sub(waited_secs).max(MIN_DELEGATE_EXEC_SECS);
        let capped = remaining.min(
            SYNC_DELEGATE_MAX_SECS
                .saturating_sub(waited_secs)
                .max(MIN_DELEGATE_EXEC_SECS),
        );
        (capped, 0)
    } else {
        let grace = 180u64.min(1200u64.saturating_sub(base));
        (base, grace)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn wait_delegated_child(
    child: &mut std::process::Child,
    run_id: &str,
    timeout_secs: u64,
    post_result_grace: std::time::Duration,
    degenerate_abort: &AtomicBool,
    terminal_result: &AtomicU8,
    hide_child_consoles: bool,
    started_at: std::time::Instant,
    last_activity_ms: &AtomicU64,
    activity_grace_secs: u64,
) -> (Option<i32>, bool) {
    let deadline = started_at + std::time::Duration::from_secs(timeout_secs);
    let hard_deadline =
        started_at + std::time::Duration::from_secs(timeout_secs.saturating_add(activity_grace_secs));
    let mut timed_out = false;
    let mut result_seen_at: Option<std::time::Instant> = None;
    let mut beat = std::time::Instant::now();
    let child_pid = child.id();
    const HIDE_BACKOFF_MS: [u64; 4] = [50, 150, 350, 600];
    let mut ignored_consoles = if cfg!(target_os = "windows") && hide_child_consoles {
        crate::pc_control::snapshot_visible_console_hwnds()
    } else {
        std::collections::HashSet::new()
    };
    let mut hide_active = cfg!(target_os = "windows") && hide_child_consoles && child_pid != 0;
    let mut hide_step: usize = 0;
    let mut next_hide_at = started_at + std::time::Duration::from_millis(HIDE_BACKOFF_MS[0]);
    let exit_code = loop {
        if hide_active && std::time::Instant::now() >= next_hide_at {
            let _ = crate::pc_control::hide_new_console_windows_for_roots(
                &[child_pid],
                &mut ignored_consoles,
            );
            hide_step += 1;
            if hide_step < HIDE_BACKOFF_MS.len() {
                next_hide_at = std::time::Instant::now()
                    + std::time::Duration::from_millis(HIDE_BACKOFF_MS[hide_step]);
            } else {
                hide_active = false;
            }
        }
        if beat.elapsed().as_secs() >= 2 {
            crate::coordination::heartbeat(run_id);
            beat = std::time::Instant::now();
        }
        match child.try_wait() {
            Ok(Some(st)) => break st.code(),
            Ok(None) => {
                if degenerate_abort.load(Ordering::Relaxed)
                    || crate::coordination::is_cancel_requested(run_id)
                {
                    crate::resource_guard::kill_process_tree(child);
                    break None;
                }
                let term_state = terminal_result.load(Ordering::Acquire);
                if term_state != RESULT_PENDING {
                    let seen_at = *result_seen_at.get_or_insert_with(std::time::Instant::now);
                    if seen_at.elapsed() >= post_result_grace {
                        crate::resource_guard::kill_process_tree(child);
                        break Some(if term_state == RESULT_OK { 0 } else { 1 });
                    }
                }
                let now = std::time::Instant::now();
                if now >= deadline {
                    let elapsed_ms = started_at.elapsed().as_millis() as u64;
                    let last_ms = last_activity_ms.load(Ordering::Relaxed);
                    let recently_active = activity_grace_secs > 0
                        && now < hard_deadline
                        && last_ms > 0
                        && elapsed_ms.saturating_sub(last_ms) < ACTIVITY_IDLE_CUTOFF_MS;
                    if !recently_active {
                        crate::resource_guard::kill_process_tree(child);
                        if term_state != RESULT_PENDING {
                            break Some(if term_state == RESULT_OK { 0 } else { 1 });
                        }
                        timed_out = true;
                        break None;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            Err(_) => break None,
        }
    };
    (exit_code, timed_out)
}

/// Ejecuta cualquier motor (`Claude`, `Codex`, `Antigravity`, `OpenCode`) de forma síncrona
/// como subagente delegado (`COCKPIT_DELEGATE_DEPTH=1`), extrayendo respuesta, uso y diffs.
pub fn run_delegated_subagent(
    mut spec: AgentLaunchSpec,
    timeout_secs: u64,
) -> Result<DelegatedResult> {
    // Oracle, reviews and summaries also use this entry point without a depth.
    // Mark the child before building arguments, including inline Codex MCP config.
    spec.env.retain(|(key, _)| !super::COORD_KEYS.contains(&key.as_str()) && key != "COCKPIT_DELEGATE_DEPTH");
    spec.env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));
    ensure_cli_installed(spec.kind)?;
    let hook_target = spec
        .model
        .as_deref()
        .unwrap_or("auto")
        .to_string();
    let mut pre_hook_warnings: Vec<String> = Vec::new();
    if spec.working_dir.join(".cockpit").join("hooks.json").is_file() {
        let start_out = crate::hooks::run_lifecycle_hooks(
            &spec.working_dir,
            crate::hooks::HookEvent::SubagentStart,
            &hook_target,
            &serde_json::json!({
                "engine": format!("{:?}", spec.kind).to_ascii_lowercase(),
                "model": spec.model,
            }),
        );
        if let Some(blocked) = start_out.blocked {
            bail!("{blocked}");
        }
        if let Some(note) = start_out.format_notes() {
            pre_hook_warnings.push(note);
        }
    }
    crate::resource_guard::start();
    let read_only = spec.permission_profile == PermissionProfile::SafeReadOnly;
    let strip_offline_roblox = !cfg!(test) && !crate::bridges::is_roblox_studio_running();
    let mut exclusive_bridges = crate::resource_guard::exclusive_bridges_for_spec_with_mode(
        read_only,
        spec.allowed_bridges.as_deref(),
        &spec.prompt,
        spec.lean_mcp,
    );
    if strip_offline_roblox {
        exclusive_bridges.retain(|b| b != "roblox-studio");
    }
    let heavy_local = crate::resource_guard::is_heavy_local_task_for_spec(
        read_only,
        &exclusive_bridges,
        &spec.prompt,
    );
    let wait_started = std::time::Instant::now();
    let wait_budget_secs = if timeout_secs <= SYNC_DELEGATE_MAX_SECS {
        timeout_secs
            .saturating_sub(MIN_DELEGATE_EXEC_SECS)
            .clamp(15, 120)
    } else if heavy_local {
        timeout_secs.saturating_sub(30).clamp(25, 300)
    } else {
        timeout_secs.clamp(15, 120)
    };
    let deadline = wait_started + std::time::Duration::from_secs(wait_budget_secs);
    let ram_deadline = wait_started + std::time::Duration::from_secs(15);
    let mut last_busy_reason;
    let permit = loop {
        match crate::resource_guard::try_subagent_permit_scoped(
            &spec.working_dir,
            &exclusive_bridges,
            heavy_local,
        ) {
            crate::resource_guard::SubagentAdmitOutcome::Granted(p) => break p,
            crate::resource_guard::SubagentAdmitOutcome::CriticalRamBlocked { ram_free_gb } => {
                if std::time::Instant::now() >= ram_deadline {
                    bail!(
                        "RAM libre crítica ({ram_free_gb:.1} GB < {:.1} GB): subagente local pesado limitado temporalmente para evitar OOM/swap. Libera RAM, espera a que termine el render/build actual o delega tareas ligeras de texto/nube.",
                        crate::resource_guard::CRITICAL_RAM_FREE_GB
                    );
                }
            }
            crate::resource_guard::SubagentAdmitOutcome::Busy { reason } => {
                last_busy_reason = reason;
                if std::time::Instant::now() >= deadline {
                    bail!("En espera de recursos ({last_busy_reason}).");
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(350));
    };
    let mut runtime_warnings = permit.warnings.clone();
    runtime_warnings.extend(pre_hook_warnings);
    let waited_ms = wait_started.elapsed().as_millis() as u64;
    if waited_ms >= 1000 && !exclusive_bridges.is_empty() {
        runtime_warnings.push(format!(
            "[Cola exclusiva {}: esperó {:.1}s para evitar conflicto de cámara/hilo]",
            exclusive_bridges.join("+"),
            waited_ms as f64 / 1000.0
        ));
    } else if waited_ms >= 1000 && heavy_local {
        runtime_warnings.push(format!(
            "[Cola 3D/pesada: esperó {:.1}s a que se liberara slot local]",
            waited_ms as f64 / 1000.0
        ));
    }
    let _permit = permit;
    let (program, mut args, display_cmd) = build_headless_invocation(&spec)?;
    let (clamped_timeout, activity_grace_secs) =
        effective_delegate_timeout_secs(timeout_secs, waited_ms);
    if spec.kind == AgentKind::Antigravity {
        crate::bridges::sanitize_antigravity_mcp_config();
        args.push("--print-timeout".into());
        args.push(format!("{}s", clamped_timeout.saturating_add(activity_grace_secs)));
    }
    let agent_id = spec.id;
    let kind = spec.kind;
    let track_git = spec.permission_profile != PermissionProfile::SafeReadOnly;
    let before_snap = if track_git {
        snapshot_worktree(&spec.working_dir)
    } else {
        std::collections::BTreeMap::new()
    };

    let cockpit_lean = spec.lean_mcp
        || spec.allowed_bridges.as_deref().is_some_and(|bridges| {
            !bridges.is_empty()
                && !bridges
                    .iter()
                    .any(|b| crate::bridges::normalize_bridge_id(b) == "cockpit")
        });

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

    let mut cmd = std::process::Command::new(&spawn_program);
    cmd.args(&spawn_args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS", "1")
        .env("COCKPIT_RUN_ID", spec.id.to_string())
        .env(
            "COCKPIT_PERMISSION_PROFILE",
            match spec.permission_profile {
                PermissionProfile::SafeReadOnly => "read_only",
                PermissionProfile::AcceptEdits => "edit",
                PermissionProfile::FullAutoBypass => "full",
            },
        )
        .env("COCKPIT_DELEGATE_DEPTH", "1")
        .env("COCKPIT_INTERACTIVE_APPROVAL", "0")
        .env("COCKPIT_LEAN_SUBAGENT", if cockpit_lean { "1" } else { "0" });

    if spec.working_dir.exists() {
        cmd.current_dir(&spec.working_dir);
    }
    if kind == AgentKind::OpenCode {
        let mut servers = crate::bridges::active_servers_filtered(
            true,
            false,
            spec.lean_mcp,
            spec.allowed_bridges.as_deref(),
        );
        if strip_offline_roblox {
            servers.retain(|s| s.id != "roblox-studio");
        }
        let mut cfg = serde_json::from_str(&crate::bridges::servers_to_opencode_json(&servers))
            .unwrap_or_else(|_| serde_json::json!({}));
        super::apply_opencode_policy(&mut cfg, &spec);
        cmd.env("OPENCODE_CONFIG_CONTENT", cfg.to_string());
    }
    for (k, v) in &spec.env {
        // Do not let a desktop config replace the restricted per-turn OpenCode policy.
        if spec.kind == AgentKind::OpenCode && k == "OPENCODE_CONFIG_CONTENT"
            && spec.env.iter().any(|(key, _)| key == "COCKPIT_REMOTE_RUN")
        {
            continue;
        }
        cmd.env(k, v);
    }
    cmd.envs(super::access_env(&spec));
    for &key in crate::bridges::mcp_gate::GATE_ENV_KEYS {
        cmd.env_remove(key);
    }
    for (key, value) in super::invocation::mcp_gate_env(&spec) {
        cmd.env(key, value);
    }
    for &key in super::COORD_KEYS {
        cmd.env_remove(key);
    }
    for (key, value) in super::coordinator_env(&spec) {
        cmd.env(key, value);
    }
    if kind == AgentKind::ClaudeCode && super::scoped_turn(&spec) && !super::coordinator_enabled(&spec) {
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
    let augmented_path = super::resolve_cli::augment_child_path(base_path.as_deref(), &program);
    if let Some(shimmed_path) = crate::cli_filter::prepend_cli_shims_to_path(augmented_path.as_deref()) {
        cmd.env("PATH", shimmed_path);
    } else if let Some(p) = augmented_path {
        cmd.env("PATH", p);
    }
    for (key, value) in proxy_changes(&spec, |key| inherited_proxy_value(&spec, key)) {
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
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let _sleep_guard = crate::watchdog::SleepGuard::acquire("Cockpit delegated agent");
    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed spawning delegated agent `{display_cmd}`"))?;
    let _pgid_guard = crate::resource_guard::ActiveAgentPgidGuard::new(child.id());
    #[cfg(windows)]
    let job_guard = crate::bridges::run_exec_hidden::attach_kill_on_close_job(&child);
    crate::coordination::begin_with_pid(&spec, child.id());
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let run_started = std::time::Instant::now();
    let degenerate_abort = Arc::new(AtomicBool::new(false));
    let terminal_result = Arc::new(AtomicU8::new(RESULT_PENDING));
    let last_activity_ms = Arc::new(AtomicU64::new(0));
    let out_shared = Arc::new(Mutex::new(OutCapture::default()));
    let err_shared = Arc::new(Mutex::new(Vec::<String>::new()));

    let out_done_rx = spawn_stdout_capture(
        agent_id,
        kind,
        stdout,
        out_shared.clone(),
        degenerate_abort.clone(),
        terminal_result.clone(),
        run_started,
        last_activity_ms.clone(),
    );
    let err_done_rx = spawn_stderr_capture(stderr, err_shared.clone());

    let (exit_code, timed_out) = wait_delegated_child(
        &mut child,
        &agent_id.to_string(),
        clamped_timeout,
        POST_RESULT_GRACE,
        &degenerate_abort,
        &terminal_result,
        cfg!(windows),
        run_started,
        &last_activity_ms,
        activity_grace_secs,
    );

    let _ = out_done_rx.recv_timeout(std::time::Duration::from_secs(2));
    let _ = err_done_rx.recv_timeout(std::time::Duration::from_millis(1200));
    crate::resource_guard::reap_agent_pgid(child.id());
    #[cfg(windows)]
    {
        drop(job_guard);
    }
    let cap = out_shared.lock().map(|g| g.clone()).unwrap_or_default();
    let err_lines = err_shared.lock().map(|g| g.clone()).unwrap_or_default();
    if spec.working_dir.join(".cockpit").join("hooks.json").is_file() {
        let stop_out = crate::hooks::run_lifecycle_hooks(
            &spec.working_dir,
            crate::hooks::HookEvent::SubagentStop,
            &hook_target,
            &serde_json::json!({
                "engine": format!("{:?}", spec.kind).to_ascii_lowercase(),
                "exit_code": exit_code,
                "timed_out": timed_out,
            }),
        );
        if let Some(note) = stop_out.format_notes() {
            runtime_warnings.push(note);
        }
    }

    Ok(finalize_delegated_result(
        &spec,
        cap,
        err_lines,
        exit_code,
        timed_out,
        degenerate_abort.load(Ordering::Relaxed),
        track_git,
        &before_snap,
        runtime_warnings,
    ))
}

#[cfg(test)]
mod timeout_budget_tests {
    use super::*;

    #[test]
    fn sync_delegate_deducts_permit_wait_to_stay_within_160s_rpc_budget() {
        assert_eq!(effective_delegate_timeout_secs(160, 0), (160, 0));
        // 45.2s wait -> rounds up to 46s -> 114s left (46 + 114 = 160s <= 160s)
        let (rem, grace) = effective_delegate_timeout_secs(160, 45_200);
        assert_eq!((rem, grace), (114, 0));
        assert!(46 + rem <= 160);

        // 30s wait on 120s sync call -> 90s left
        assert_eq!(effective_delegate_timeout_secs(120, 30_000), (90, 0));

        // Extreme wait still preserves minimum 15s floor
        assert_eq!(effective_delegate_timeout_secs(160, 155_000), (15, 0));

        // Background delegate (>160s) preserves full timeout + activity grace
        assert_eq!(effective_delegate_timeout_secs(300, 50_000), (300, 180));
    }
}
