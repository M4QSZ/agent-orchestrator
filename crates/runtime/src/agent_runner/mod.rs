//! Lanzador y gestor de procesos para los agentes CLI (`Claude Code`, `Codex CLI`,
//! `Antigravity` y `OpenCode`) en modo headless asíncrono, PTY interactivo y subagente delegado.

use orchestrator_core::{AgentLaunchSpec, PermissionProfile};

/// Only the local root of an explicitly coordinated turn may fan out.
/// Never infer this permission from the desktop's environment or UI settings.
fn nested(spec: &AgentLaunchSpec) -> bool {
    spec.env.iter().any(|(key, value)| key == "COCKPIT_DELEGATE_DEPTH" && value != "0")
}

fn coordinator_enabled(spec: &AgentLaunchSpec) -> bool {
    !nested(spec)
        && !spec.env.iter().any(|(key, _)| key == "COCKPIT_REMOTE_RUN")
        && spec.env.iter().rev().find(|(key, _)| key == "COCKPIT_COORDINATOR")
            .is_some_and(|(_, value)| value == "1")
}

fn local_chat(spec: &AgentLaunchSpec) -> bool {
    !nested(spec) && !spec.env.iter().any(|(k,_)| k == "COCKPIT_REMOTE_RUN")
        && spec.env.iter().any(|(k,_)| k == "COCKPIT_THREAD_ID")
}

fn turn_servers(spec: &AgentLaunchSpec, lean: bool) -> Vec<crate::bridges::ServerSpec> {
    let (pc, allowed) = turn_server_policy(spec);
    crate::bridges::active_servers_filtered(true, pc, lean, allowed.as_deref())
}

fn turn_server_policy(spec: &AgentLaunchSpec) -> (bool, Option<Vec<String>>) {
    let mut allowed = spec.allowed_bridges.clone();
    if local_chat(spec) && let Some(list) = allowed.as_mut()
        && !list.is_empty() && !list.iter().any(|k| k.eq_ignore_ascii_case("cockpit"))
    {
        list.push("cockpit".into());
    }
    let pc = spec.pc_control && spec.permission_profile != PermissionProfile::SafeReadOnly
        && !spec.env.iter().any(|(k,_)| k == "COCKPIT_REMOTE_RUN");
    (pc, allowed)
}

fn scoped_turn(spec: &AgentLaunchSpec) -> bool {
    spec.env.iter().any(|(key, _)| matches!(key.as_str(),
        "COCKPIT_COORDINATOR" | "COCKPIT_THREAD_ID" | "COCKPIT_REMOTE_RUN" | "COCKPIT_DELEGATE_DEPTH"))
}

const COORD_KEYS: &[&str] = &[
    "COCKPIT_COORDINATOR", "COCKPIT_COORD_PROJECT", "COCKPIT_COORD_WRITE",
    "COCKPIT_PIN_ENGINE", "COCKPIT_PIN_MODEL", "COCKPIT_PIN_EFFORT",
];

// Build per-turn policy from the selected profile, never from the launching shell.
fn access_env(spec: &AgentLaunchSpec) -> [(&'static str, &'static str); 2] {
    let (profile, approval) = match spec.permission_profile {
        PermissionProfile::SafeReadOnly => ("read_only", "0"),
        PermissionProfile::AcceptEdits => ("edit", if nested(spec) { "0" } else { "high" }),
        PermissionProfile::FullAutoBypass => ("full", "0"),
    };
    [("COCKPIT_PERMISSION_PROFILE", profile), ("COCKPIT_INTERACTIVE_APPROVAL", approval)]
}

pub(super) fn stable_dedup_scope(spec: &AgentLaunchSpec) -> Option<String> {
    if nested(spec) {
        return None;
    }
    if let Some((_, explicit)) = spec.env.iter().rev().find(|(k, _)| k == "COCKPIT_DEDUP_SCOPE") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() && !trimmed.starts_with("turn:") {
            return Some(trimmed.to_string());
        }
    }
    if let Some((_, tid)) = spec.env.iter().rev().find(|(k, _)| k == "COCKPIT_THREAD_ID") {
        let tid = tid.trim();
        if !tid.is_empty() {
            let epoch = spec
                .env
                .iter()
                .rev()
                .find(|(k, _)| k == "COCKPIT_THREAD_EPOCH" || k == "COCKPIT_SESSION_EPOCH")
                .map(|(_, v)| v.trim())
                .filter(|v| !v.is_empty())
                .unwrap_or("0");
            return Some(format!("{:?}:thread:{tid}:e{epoch}", spec.kind));
        }
    }
    spec.resume_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|sid| format!("{:?}:{sid}", spec.kind))
}

fn bridge_env(spec: &AgentLaunchSpec) -> Vec<(String, String)> {
    let mut env = coordinator_env(spec);
    env.extend(access_env(spec).map(|(k, v)| (k.into(), v.into())));
    if !spec.working_dir.as_os_str().is_empty() {
        env.push(("COCKPIT_PROJECT_ROOT".into(), spec.working_dir.to_string_lossy().into_owned()));
    }
    for key in [
        "COCKPIT_THREAD_ID",
        "COCKPIT_REMOTE_RUN",
        "COCKPIT_MCP_PROFILE",
        "COCKPIT_IS_ASSISTANT_BOT",
        "COCKPIT_PET_CHAT_MANAGER",
        "COCKPIT_MANAGED_BY_BOT",
    ] {
        if let Some(pair) = spec.env.iter().rev().find(|(k, _)| k == key) {
            env.push(pair.clone());
        }
    }
    if let Some(scope) = stable_dedup_scope(spec) {
        env.push(("COCKPIT_DEDUP_SCOPE".into(), scope));
    } else if let Some(pair) = spec.env.iter().rev().find(|(k, _)| k == "COCKPIT_DEDUP_SCOPE") {
        env.push(pair.clone());
    }
    env
}

fn coordinator_env(spec: &AgentLaunchSpec) -> Vec<(String, String)> {
    let enabled = coordinator_enabled(spec);
    let mut env = vec![("COCKPIT_COORDINATOR".into(), if enabled { "1" } else { "0" }.into())];
    if enabled {
        env.push(("COCKPIT_COORD_PROJECT".into(), spec.working_dir.to_string_lossy().into_owned()));
        let writable = spec.permission_profile != PermissionProfile::SafeReadOnly;
        env.push(("COCKPIT_COORD_WRITE".into(), if writable { "1" } else { "0" }.into()));
        for key in ["COCKPIT_PIN_ENGINE", "COCKPIT_PIN_MODEL", "COCKPIT_PIN_EFFORT"] {
            if let Some(pair) = spec.env.iter().rev().find(|(k, _)| k == key) {
                env.push(pair.clone());
            }
        }
    }
    env
}

// OpenCode --auto governs approvals, not model routing. Its native Task tool
// is controlled through the per-process permission map in every access profile.
fn apply_opencode_policy(cfg: &mut serde_json::Value, spec: &AgentLaunchSpec) {
    if scoped_turn(spec) && !coordinator_enabled(spec) {
        cfg["permission"]["task"] = serde_json::json!("deny");
    }
    if spec.env.iter().any(|(key, _)| key == "COCKPIT_REMOTE_RUN") {
        // The remote path does not attach PC tools. Prevent the global OpenCode
        // config from supplying desktop Chrome behind the per-turn policy.
        for bridge in ["chrome-devtools", "playwright"] {
            cfg["mcp"]["servers"][bridge] = serde_json::json!({
                "type": "local", "command": [], "disabled": true,
            });
        }
    }
    if cfg["mcp"]["servers"]["cockpit"].is_object() {
        for (key, value) in bridge_env(spec) {
            cfg["mcp"]["servers"]["cockpit"]["environment"][key] = serde_json::Value::String(value);
        }
    }
}

mod agy_settings;
mod context_expand;
mod delegated;
mod delegated_capture;
mod headless;
mod invocation;
mod invocation_engines;
mod proxy;
mod pty;
mod resolve_cli;
mod stream_meta;
mod worktree_diff;

#[cfg(test)]
mod tests;

pub use context_expand::expand_at_context_in_prompt;
pub use delegated::run_delegated_subagent;
pub use headless::spawn_agent_headless;
pub use invocation::{
    build_headless_invocation, prompt_needs_optional_bridges,
    prompt_or_workspace_needs_optional_bridges, requested_optional_bridges,
    requested_optional_bridges_for_turn, select_enabled_optional_bridges,
};
#[allow(unused_imports)]
pub(crate) use proxy::cockpit_proxy_keys;
pub use proxy::{AgentInputCommand, DelegatedResult, RunningAgent, uses_cockpit_proxy};
pub use pty::spawn_agent_pty;
#[cfg(unix)]
pub(crate) use resolve_cli::find_unix_cli_path;
pub(crate) use resolve_cli::{augment_child_path, resolve_executable_for_pty};
pub(crate) use stream_meta::is_capture_media_path;
