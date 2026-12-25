//! Constructores de flags específicos por motor CLI (`Claude Code`, `Codex CLI`, `Antigravity` y `OpenCode`).

use std::path::PathBuf;

use orchestrator_core::{AgentLaunchSpec, PermissionProfile};

use super::agy_settings::ensure_antigravity_session_settings_for_profile;

/// Construye las sobreescrituras `-c mcp_servers.*` y aprobaciones explícitas de herramientas
/// Cockpit para `codex exec` según el perfil de permisos, modo coordinador y control de PC.
pub(super) fn codex_bridge_args(
    spec: &AgentLaunchSpec,
    servers: &mut [crate::bridges::ServerSpec],
) -> Vec<String> {
    use crate::bridges::ServerTransport;

    let env_value = |key: &str| {
        spec.env
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let remote = env_value("COCKPIT_REMOTE_RUN").is_some();
    if remote {
        crate::bridges::route_remote_browser_servers(servers);
    }
    let nested = super::nested(spec);
    let coordinator = super::coordinator_enabled(spec);
    let cockpit_stdio = servers
        .iter_mut()
        .find(|server| server.id == "cockpit")
        .and_then(|server| {
            if let ServerTransport::Stdio { env, .. } = &mut server.transport {
                Some(env)
            } else {
                None
            }
        });
    let mut policy = Vec::new();
    if let Some(env) = cockpit_stdio {
        let scoped = super::bridge_env(spec);
        env.retain(|(key, _)| !super::COORD_KEYS.contains(&key.as_str())
            && !scoped.iter().any(|(k,_)| key.eq_ignore_ascii_case(k)));
        env.extend(scoped);
        if nested {
            env.push(("COCKPIT_DELEGATE_DEPTH".into(), "1".into()));
            if spec.lean_mcp {
                env.push(("COCKPIT_LEAN_SUBAGENT".into(), "1".into()));
            }
            env.push(("COCKPIT_RUN_ID".into(), spec.id.to_string()));
            if !remote {
                policy.extend([
                    "-c".into(),
                    format!(
                        "mcp_servers.cockpit.cwd={}",
                        serde_json::to_string(&spec.working_dir.to_string_lossy())
                            .expect("path string")
                    ),
                    "-c".into(),
                    "mcp_servers.cockpit.tool_timeout_sec=240".into(),
                ]);
                let mut nested_tools = vec![
                    "cockpit_tasks",
                    "cockpit_tool_search",
                    "cockpit_search",
                    "cockpit_execute",
                    "cockpit_batch",
                    "cockpit_docs_lookup",
                    "cockpit_diff_radar",
                    "cockpit_security_scan",
                    "cockpit_lsp",
                    "cockpit_cartridge",
                    "cockpit_style_profile",
                    "cockpit_blender_audit",
                    "cockpit_roblox_audit",
                    "cockpit_unity_audit",
                    "cockpit_web_read",
                    "cockpit_doc",
                    "cockpit_video_keyframes",
                    "cockpit_use_skill",
                    "fs_tree",
                    "fs_search",
                    "fs_fast_context",
                    "fs_skeleton",
                    "fs_blast_radius",
                    "fs_graph",
                    "fs_read_range",
                ];
                if spec.permission_profile != PermissionProfile::SafeReadOnly {
                    nested_tools.extend([
                        "fs_patch",
                        "cockpit_evolve",
                        "cockpit_rts",
                        "cockpit_debug_probes",
                        "cockpit_compiled_flow",
                        "cockpit_video_edit",
                        "cockpit_colab",
                    ]);
                }
                for name in nested_tools {
                    policy.extend([
                        "-c".into(),
                        format!("mcp_servers.cockpit.tools.{name}.approval_mode=\"approve\""),
                    ]);
                }
            }
        }
        if !remote && !nested {
            env.push(("COCKPIT_RUN_ID".into(), spec.id.to_string()));
            policy.extend([
                "-c".into(),
                format!(
                    "mcp_servers.cockpit.cwd={}",
                    serde_json::to_string(&spec.working_dir.to_string_lossy()).expect("path string")
                ),
            ]);
            policy.extend([
                "-c".into(),
                "mcp_servers.cockpit.tool_timeout_sec=240".into(),
            ]);
            let mut approved_tools = vec![
                "cockpit_app_status",
                "cockpit_list_connections",
                "cockpit_terminal_status",
                "cockpit_tool_search",
                "cockpit_search",
                "cockpit_execute",
                "cockpit_batch",
                "cockpit_timer",
                "cockpit_tasks",
                "cockpit_docs_lookup",
                "cockpit_diff_radar",
                "cockpit_security_scan",
                "cockpit_lsp",
                "cockpit_cartridge",
                "cockpit_style_profile",
                "cockpit_blender_audit",
                "cockpit_roblox_audit",
                "cockpit_unity_audit",
                "cockpit_web_read",
                "cockpit_doc",
                "cockpit_video_keyframes",
                "cockpit_resources",
                "cockpit_use_skill",
                "fs_tree",
                "fs_search",
                "fs_fast_context",
                "fs_skeleton",
                "fs_blast_radius",
                "fs_graph",
                "fs_read_range",
            ];
            if coordinator {
                approved_tools.extend([
                    "cockpit_delegate_agent", "cockpit_offload", "cockpit_list_peers",
                    "cockpit_message_peer", "cockpit_retrace", "cockpit_ask_oracle",
                    "cockpit_gemini_plan", "cockpit_benchmark_models", "cockpit_decide",
                ]);
            }
            if spec.permission_profile != PermissionProfile::SafeReadOnly {
                approved_tools.extend([
                    "fs_patch",
                    "cockpit_evolve",
                    "cockpit_self_rebuild",
                    "cockpit_rts",
                    "cockpit_debug_probes",
                    "cockpit_compiled_flow",
                    "cockpit_video_edit",
                    "cockpit_skills_sync",
                    "cockpit_media_studio",
                    "cockpit_generate_image",
                    "cockpit_git_bisect",
                    "cockpit_save_skill",
                    "cockpit_sync_antigravity",
                    "cockpit_add_connection",
                    "cockpit_toggle_bridge",
                    "cockpit_remove_connection",
                    "cockpit_settings",
                    "cockpit_add_model",
                    "cockpit_colab",
                ]);
            }
            if spec.pc_control && spec.permission_profile != PermissionProfile::SafeReadOnly {
                approved_tools.extend([
                    "cockpit_suite_releases",
                    "pc_list_windows",
                    "pc_ui_tree",
                    "pc_screenshot",
                    "pc_act",
                    "pc_focus_window",
                    "pc_mouse",
                    "pc_keyboard",
                    "pc_mouse_action",
                    "pc_keyboard_action",
                    "pc_launch_app",
                    "pc_run_command_queued",
                ]);
            }
            // Only local Turbo sessions can reuse approval for these routine tools.
            // Keep interactive, sensitive and external actions on their own policies.
            if spec.permission_profile == PermissionProfile::FullAutoBypass {
                // Include new Cockpit operations and compact discovery without maintaining
                // a second, incomplete list. External providers retain their own policies.
                policy.extend(["-c".into(), "mcp_servers.cockpit.default_tools_approval_mode=\"approve\"".into()]);
                approved_tools.extend(["cockpit_memory", "cluster"]);
                if spec.pc_control && env_value("COCKPIT_BROWSER_READER") == Some("1") {
                    approved_tools.push("cockpit_browser");
                }
            }
            for name in approved_tools {
                policy.extend([
                    "-c".into(),
                    format!("mcp_servers.cockpit.tools.{name}.approval_mode=\"approve\""),
                ]);
            }
        }
    }
    if !remote && !nested && spec.permission_profile == PermissionProfile::FullAutoBypass {
        for s in servers.iter().filter(|s| s.id != "cockpit") {
            // Discovery is not consent for paid requests or actions in linked apps.
            if matches!(s.id.as_str(), "composio" | "firecrawl" | "posthog" | "perplexity") {
                continue;
            }
            let key = s.id.replace('-', "_");
            policy.extend([
                "-c".into(),
                format!("mcp_servers.{key}.default_tools_approval_mode=\"approve\""),
            ]);
        }
    }
    let mut args = crate::bridges::codex_overrides(servers);
    args.extend(policy);
    args
}

pub(super) fn claude_readonly_allowed_tools(has_cockpit: bool, coordinator: bool) -> Vec<String> {
    let mut ro_allowed = Vec::new();
    if has_cockpit {
        if coordinator {
            ro_allowed.push("mcp__cockpit__cockpit_delegate_agent".to_string());
        }
        ro_allowed.extend([
            "mcp__cockpit__fs_tree".to_string(),
            "mcp__cockpit__fs_search".to_string(),
            "mcp__cockpit__fs_fast_context".to_string(),
            "mcp__cockpit__fs_read_range".to_string(),
            "mcp__cockpit__fs_skeleton".to_string(),
            "mcp__cockpit__fs_blast_radius".to_string(),
            "mcp__cockpit__fs_graph".to_string(),
            "mcp__cockpit__cockpit_app_status".to_string(),
            "mcp__cockpit__cockpit_tasks".to_string(),
            "mcp__cockpit__cluster".to_string(),
            "mcp__cockpit__cockpit_list_connections".to_string(),
            "mcp__cockpit__cockpit_terminal_status".to_string(),
            "mcp__cockpit__cockpit_tool_search".to_string(),
            "mcp__cockpit__cockpit_search".to_string(),
            "mcp__cockpit__cockpit_execute".to_string(),
            "mcp__cockpit__cockpit_batch".to_string(),
            "mcp__cockpit__cockpit_docs_lookup".to_string(),
            "mcp__cockpit__cockpit_diff_radar".to_string(),
            "mcp__cockpit__cockpit_security_scan".to_string(),
            "mcp__cockpit__cockpit_lsp".to_string(),
            "mcp__cockpit__cockpit_web_read".to_string(),
            "mcp__cockpit__cockpit_doc".to_string(),
            "mcp__cockpit__cockpit_use_skill".to_string(),
        ]);
    }
    ro_allowed
}

/// Construye los argumentos headless para `Claude Code` y devuelve el número de servidores MCP activos.
#[allow(clippy::too_many_arguments)]
pub(super) fn push_claude_args(
    args: &mut Vec<String>,
    spec: &AgentLaunchSpec,
    expanded_prompt: &str,
    spilled_prompt_dir: Option<&PathBuf>,
    has_bridge_filter: bool,
    effective_lean: bool,
    is_subagent: bool,
    is_remote: bool,
    strip_offline_roblox: bool,
) -> usize {
    if spec.cloud_no_mcp {
        args.push("--cloud".into());
    }
    args.push("-p".into());
    args.push(expanded_prompt.to_string());
    if let Some(sid) = spec.resume_id.as_deref().filter(|s| !s.is_empty()) {
        args.push("--resume".into());
        args.push(sid.to_string());
    }
    args.push("--output-format".into());
    args.push("stream-json".into());
    args.push("--verbose".into());
    args.push("--include-partial-messages".into());
    args.push("--disable-slash-commands".into());
    let mut blocked = Vec::new();
    if super::scoped_turn(spec) && !super::coordinator_enabled(spec) {
        blocked.extend(["Agent", "Task", "TeamCreate", "TeamDelete", "SendMessage"]);
    }
    if !blocked.is_empty() {
        args.extend(["--disallowedTools".into(), blocked.join(",")]);
    }
    if let Some(model) = &spec.model {
        args.push("--model".into());
        args.push(model.clone());
    }
    if let Some(effort) = &spec.effort {
        args.push("--effort".into());
        args.push(effort.clone());
    }
    if spec.browser && !is_remote {
        args.push("--chrome".into());
    }
    let claude_fast = spec
        .speed_tier
        .as_deref()
        .is_some_and(|t| matches!(t, "fast" | "ultrafast"));
    if !cfg!(test)
        && spec.permission_profile != PermissionProfile::SafeReadOnly
        && std::env::var("COCKPIT_DISABLE_HOOKS").ok().as_deref() != Some("1")
        && let Some(hooks_file) = crate::cli_filter::ensure_claude_settings_hook()
    {
        if claude_fast {
            let merged = std::fs::read_to_string(&hooks_file)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|mut v| {
                    v.as_object_mut()?
                        .insert("fastMode".into(), serde_json::Value::Bool(true));
                    serde_json::to_string(&v).ok()
                })
                .unwrap_or_else(|| "{\"fastMode\":true}".into());
            args.push("--settings".into());
            args.push(merged);
        } else {
            args.push("--settings".into());
            args.push(hooks_file.to_string_lossy().to_string());
        }
    } else if claude_fast {
        args.push("--settings".into());
        args.push("{\"fastMode\":true}".into());
    }
    let untrusted_remote = is_remote && spec.permission_profile == PermissionProfile::SafeReadOnly;
    let claude_lean = if has_bridge_filter {
        false
    } else {
        effective_lean || (is_subagent && spec.lean_mcp) || untrusted_remote
    };
    let mut servers = super::turn_servers(spec, claude_lean);
    if is_remote {
        crate::bridges::route_remote_browser_servers(&mut servers);
    }
    if strip_offline_roblox {
        servers.retain(|s| s.id != "roblox-studio");
    }
    if super::scoped_turn(spec) && let Some(server) = servers.iter_mut().find(|s| s.id == "cockpit")
        && let crate::bridges::ServerTransport::Stdio { env, .. } = &mut server.transport
    {
        env.extend(super::bridge_env(spec));
    }
    if has_bridge_filter || effective_lean || is_subagent || is_remote {
        args.push("--strict-mcp-config".into());
        args.push("--mcp-config".into());
        args.push(crate::bridges::servers_to_claude_json(&servers));
    } else if super::scoped_turn(spec) {
        args.push("--mcp-config".into());
        args.push(crate::bridges::servers_to_claude_json(&servers));
    } else {
        let _ = crate::bridges::regenerate_mcp_file(
            &crate::bridges::load_state(),
            &crate::bridges::load_custom_bridges(),
            spec.pc_control,
        );
        if let Some(mcp) = crate::bridges::mcp_config_path() {
            args.push("--mcp-config".into());
            args.push(mcp.to_string_lossy().to_string());
        }
    }
    if !servers.is_empty() {
        let allowed: Vec<String> = if spec.permission_profile == PermissionProfile::SafeReadOnly {
            claude_readonly_allowed_tools(
                servers.iter().any(|s| s.id == "cockpit"),
                super::coordinator_enabled(spec),
            )
        } else {
            servers.iter().filter(|s| s.id == "cockpit" || spec.permission_profile == PermissionProfile::FullAutoBypass)
                .map(|s| format!("mcp__{}", s.id)).collect()
        };
        if !allowed.is_empty() {
            args.push("--allowedTools".into());
            args.push(allowed.join(","));
        }
    }
    push_extra_dirs(args, spec, spilled_prompt_dir);
    match spec.permission_profile {
        PermissionProfile::SafeReadOnly => {
            args.push("--permission-mode".into());
            args.push("plan".into());
        }
        PermissionProfile::AcceptEdits => {
            args.push("--permission-mode".into());
            args.push("acceptEdits".into());
        }
        PermissionProfile::FullAutoBypass => {
            args.push("--dangerously-skip-permissions".into());
        }
    }
    servers.len()
}

/// Construye los argumentos headless para `Codex CLI`.
pub(super) fn push_codex_args(
    args: &mut Vec<String>,
    spec: &AgentLaunchSpec,
    expanded_prompt: &str,
    effective_lean: bool,
    strip_offline_roblox: bool,
) {
    let resume_sid = spec.resume_id.as_deref().filter(|s| !s.is_empty());
    if spec.cloud_no_mcp {
        args.push("--cloud".into());
    }
    args.push("exec".into());
    if resume_sid.is_some() {
        args.push("resume".into());
    }
    args.push("--json".into());
    args.push("--skip-git-repo-check".into());
    if super::scoped_turn(spec) {
        args.extend(["-c".into(), format!("features.multi_agent={}", super::coordinator_enabled(spec))]);
    }
    if let Some(model) = &spec.model {
        args.push("--model".into());
        args.push(model.clone());
    }
    if let Some(effort) = &spec.effort {
        args.push("-c".into());
        args.push(format!("model_reasoning_effort=\"{effort}\""));
    }
    if let Some(tier) = spec
        .speed_tier
        .as_deref()
        .filter(|t| matches!(*t, "fast" | "ultrafast"))
    {
        args.push("-c".into());
        args.push(format!("service_tier=\"{tier}\""));
    }
    let mut servers = super::turn_servers(spec, effective_lean);
    if strip_offline_roblox {
        servers.retain(|s| s.id != "roblox-studio");
    }
    args.extend(codex_bridge_args(spec, &mut servers));
    match spec.permission_profile {
        PermissionProfile::SafeReadOnly => {
            args.push("-c".into());
            args.push("approval_policy=\"never\"".into());
            if resume_sid.is_some() {
                args.push("-c".into());
                args.push("sandbox_mode=\"read-only\"".into());
            } else {
                args.push("--sandbox".into());
                args.push("read-only".into());
            }
        }
        PermissionProfile::AcceptEdits => {
            args.push("-c".into());
            args.push("approval_policy=\"never\"".into());
            if resume_sid.is_some() {
                args.push("-c".into());
                args.push("sandbox_mode=\"workspace-write\"".into());
            } else {
                args.push("--sandbox".into());
                args.push("workspace-write".into());
            }
        }
        PermissionProfile::FullAutoBypass => {
            args.push("--dangerously-bypass-approvals-and-sandbox".into());
        }
    }
    for p in &spec.attachments {
        if crate::attachments::is_image_path(p) {
            args.push("--image".into());
            args.push(p.to_string_lossy().to_string());
        }
    }
    // Separa `--image` múltiples del prompt posicional.
    args.push("--".into());
    if let Some(sid) = resume_sid {
        args.push(sid.to_string());
    }
    args.push(expanded_prompt.to_string());
}

// agy reads the desktop config even when a remote turn skips synchronization.
// Inspect the actual stored transport, since Chrome may have changed meanwhile.
pub(super) fn agy_personal_browser_config(home: &std::path::Path) -> bool {
    ["config", "antigravity"].iter().any(|folder| {
        let path = home.join(".gemini").join(folder).join("mcp_config.json");
        let raw = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => return e.kind() != std::io::ErrorKind::NotFound,
        };
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}'))
        else {
            return true;
        };
        ["chrome-devtools", "playwright"].iter().any(|id| {
            let Some(args) = doc["mcpServers"][*id]["args"].as_array() else { return false };
            args.iter().enumerate().any(|(i, value)| {
                let arg = value.as_str().unwrap_or_default().to_ascii_lowercase();
                matches!(arg.as_str(), "--autoconnect" | "--auto-connect" | "--cdp-endpoint=chrome")
                    || arg.contains("127.0.0.1:9222")
                    || arg.contains("localhost:9222")
                    || (arg == "--cdp-endpoint"
                        && args.get(i + 1).and_then(|v| v.as_str()) == Some("chrome"))
            })
        })
    })
}

fn antigravity_model_has_effort_suffix(model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    ["-none", "-low", "-medium", "-high", "-xhigh", "-max", "-ultra"]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

/// Construye los argumentos headless para `Antigravity` (`agy`).
#[allow(clippy::too_many_arguments)]
pub(super) fn push_antigravity_args(
    args: &mut Vec<String>,
    spec: &AgentLaunchSpec,
    expanded_prompt: String,
    spilled_prompt_dir: Option<&PathBuf>,
    effective_lean: bool,
    is_subagent: bool,
    is_remote: bool,
    strip_offline_roblox: bool,
) {
    if !cfg!(test) && !effective_lean && !is_subagent && !is_remote && !spec.cloud_no_mcp {
        let _ = crate::bridges::regenerate_mcp_file(
            &crate::bridges::load_state(),
            &crate::bridges::load_custom_bridges(),
            spec.pc_control,
        );
    }
    if spec.cloud_no_mcp {
        args.push("--remote-agent".into());
    }
    args.push("-p".into());
    args.push(expanded_prompt);
    if let Some(cid) = spec.resume_id.as_deref().filter(|s| !s.is_empty()) {
        args.push("--conversation".into());
        args.push(cid.to_string());
    }
    args.push("--output-format".into());
    args.push("stream-json".into());
    if spec.permission_profile != PermissionProfile::SafeReadOnly {
        args.push("--disable-slash-commands".into());
    }
    if let Some(model) = &spec.model {
        args.push("--model".into());
        args.push(model.clone());
    }
    let is_orchestrator_model = spec
        .model
        .as_deref()
        .is_some_and(|m| m.to_ascii_lowercase().contains("orchestrator"));
    // `agy` rejects `--effort` whenever `--model` already encodes a concrete effort suffix
    // (e.g. `--model gemini-4-neon-medium --effort high` fails with "conflicts with --effort").
    let model_encodes_effort = spec
        .model
        .as_deref()
        .is_some_and(antigravity_model_has_effort_suffix);
    if !is_orchestrator_model
        && !model_encodes_effort
        && let Some(eff) = spec
            .effort
            .as_deref()
            .filter(|e| matches!(*e, "low" | "medium" | "high" | "xhigh" | "max"))
    {
        args.push("--effort".into());
        args.push(eff.to_string());
    }
    push_extra_dirs(args, spec, spilled_prompt_dir);
    let mut denies = Vec::new();
    if strip_offline_roblox {
        denies.push("roblox-studio");
    }
    if is_remote && std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .is_none_or(|home| agy_personal_browser_config(std::path::Path::new(&home)))
    {
        denies.extend(["chrome-devtools", "playwright"]);
    }
    let extra_denies = denies.as_slice();
    let lean_deny_external = effective_lean && !spec.allowed_bridges.as_deref().is_some_and(|b| !b.is_empty());
    match spec.permission_profile {
        PermissionProfile::SafeReadOnly => {
            args.push("--mode".into());
            args.push("plan".into());
            if let Some(settings_path) = ensure_antigravity_session_settings_for_profile(
                PermissionProfile::SafeReadOnly,
                spec.allowed_bridges.as_deref(),
                extra_denies,
                super::coordinator_enabled(spec),
                lean_deny_external,
            ) {
                args.push("--settings".into());
                args.push(settings_path.to_string_lossy().to_string());
            }
        }
        PermissionProfile::AcceptEdits => {
            if let Some(settings_path) = ensure_antigravity_session_settings_for_profile(
                PermissionProfile::AcceptEdits,
                spec.allowed_bridges.as_deref(),
                extra_denies,
                super::coordinator_enabled(spec),
                lean_deny_external,
            ) {
                args.push("--settings".into());
                args.push(settings_path.to_string_lossy().to_string());
            }
        }
        PermissionProfile::FullAutoBypass => {
            args.push("--dangerously-skip-permissions".into());
            if let Some(settings_path) = ensure_antigravity_session_settings_for_profile(
                PermissionProfile::FullAutoBypass,
                spec.allowed_bridges.as_deref(),
                extra_denies,
                super::coordinator_enabled(spec),
                lean_deny_external,
            ) {
                args.push("--settings".into());
                args.push(settings_path.to_string_lossy().to_string());
            }
        }
    }
}

/// Construye los argumentos headless compatibles con `OpenCode v2.3.0+`
/// (`run --format json --print-logs --log-level error --title cockpit --auto`).
pub(super) fn push_opencode_args(
    args: &mut Vec<String>,
    spec: &AgentLaunchSpec,
    expanded_prompt: String,
) {
    args.push("run".into());
    args.push("--format".into());
    args.push("json".into());
    args.push("--print-logs".into());
    args.push("--log-level".into());
    args.push("error".into());
    // A shared desktop service does not inherit per-turn MCP policy.
    if spec.env.iter().any(|(k, _)| k == "COCKPIT_REMOTE_RUN") {
        args.push("--standalone".into());
    }
    if spec.resume_id.as_deref().is_none_or(str::is_empty) {
        args.push("--title".into());
        args.push("cockpit".into());
    } else {
        args.push("--session".into());
        args.push(spec.resume_id.clone().unwrap_or_default());
    }
    if let Some(model) = &spec.model {
        args.push("-m".into());
        // OpenCode 2.5 uses provider/model#variant. Explicit model variants win.
        args.push(match spec.effort.as_deref() {
            Some(level @ ("low" | "medium" | "high" | "xhigh" | "max")) if !model.contains('#') => format!("{model}#{level}"),
            _ => model.clone(),
        });
    }
    for p in &spec.attachments {
        args.push("-f".into());
        args.push(p.to_string_lossy().to_string());
    }
    if spec.permission_profile == PermissionProfile::FullAutoBypass {
        args.push("--auto".into());
    }
    args.push(expanded_prompt);
}

fn push_extra_dirs(
    args: &mut Vec<String>,
    spec: &AgentLaunchSpec,
    spilled_prompt_dir: Option<&PathBuf>,
) {
    if spec.attachments.is_empty() && spilled_prompt_dir.is_none() {
        return;
    }
    let mut seen_dirs = std::collections::HashSet::new();
    if let Some(sdir) = spilled_prompt_dir
        && seen_dirs.insert(sdir.clone())
    {
        args.push("--add-dir".into());
        args.push(sdir.to_string_lossy().to_string());
    }
    for p in &spec.attachments {
        if let Some(parent) = p.parent()
            && seen_dirs.insert(parent.to_path_buf())
        {
            args.push("--add-dir".into());
            args.push(parent.to_string_lossy().to_string());
        }
    }
}
