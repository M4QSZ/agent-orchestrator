//! Refresco paralelo en vivo de modelos desde `agy`, `opencode`, Codex cache y Claude Code.

use std::collections::BTreeSet;
use std::path::PathBuf;

use chrono::Utc;
use orchestrator_core::AgentKind;

use super::config_jsonc::read_opencode_connected_providers;
use super::parse_cli::{
    parse_agy_models_output, parse_claude_discovered_models, parse_codex_models_cache,
};
use super::parse_opencode::parse_opencode_models_output;
use super::store::{
    DiscoveredModel, DiscoveredModelsCache, load_discovered_cache, save_discovered_cache,
};
use crate::agent_runner::resolve_executable_for_pty;

fn run_hidden_cli_stdout(
    kind: AgentKind,
    args: &[&str],
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Option<String> {
    let args_vec: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let (program, cmd_args) = resolve_executable_for_pty(kind.executable_name(), &args_vec);
    #[cfg(unix)]
    let program = if kind == AgentKind::Antigravity
        && program == "agy"
        && let Some(bin) = std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".agy/bin/agy"))
            .filter(|bin| bin.is_file())
        && !std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join("agy").is_file()))
    {
        bin.to_string_lossy().into_owned()
    } else {
        program
    };
    let mut cmd = crate::bridges::hidden_console_command(&program, &cmd_args);
    let path = std::env::var_os("PATH");
    if let Some(augmented) =
        crate::agent_runner::augment_child_path(path.as_deref(), kind.executable_name())
    {
        cmd.env("PATH", augmented);
    }
    for (k, v) in crate::accounts::env_for(kind, profile) {
        cmd.env(k, v);
    }
    crate::accounts::apply_proxy_env(&mut cmd, kind, proxy);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("NO_COLOR", "1")
        .env("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS", "1");
    let out = crate::accounts::run_command_output_timeout(
        &mut cmd,
        std::time::Duration::from_secs(20),
    )
    .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    Some(orchestrator_core::AnsiParser::strip_ansi(&raw))
}

/// Refresca los modelos en vivo de los cuatro motores y persiste `discovered-models.json`.
pub fn refresh_discovered_models() -> DiscoveredModelsCache {
    let proxy = crate::router::detect_live_proxy_url();
    refresh_discovered_models_with_options(&[None, None, None, None], proxy.as_deref())
}

/// Refresca los modelos en vivo respetando los perfiles activos `[Claude, Codex, AGY, OpenCode]` y proxy opcional.
pub fn refresh_discovered_models_with_options(
    profiles: &[Option<String>; 4],
    proxy: Option<&str>,
) -> DiscoveredModelsCache {
    let mut merged: Vec<DiscoveredModel> = Vec::new();
    let mut seen: BTreeSet<(u8, String)> = BTreeSet::new();
    let kind_ord = |k: AgentKind| match k {
        AgentKind::ClaudeCode => 0,
        AgentKind::CodexCli => 1,
        AgentKind::Antigravity => 2,
        AgentKind::OpenCode => 3,
    };

    let mut push_all = |items: Vec<DiscoveredModel>| {
        for m in items {
            let key = (kind_ord(m.kind), m.id.to_ascii_lowercase());
            if seen.insert(key) {
                merged.push(m);
            }
        }
    };

    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let claude_profile = profiles[0].as_deref();
    let codex_profile = profiles[1].as_deref();
    let agy_profile = profiles[2].as_deref();
    let oc_profile = profiles[3].as_deref();

    let previous = load_discovered_cache();
    let prev_for = |kind: AgentKind| -> Vec<DiscoveredModel> {
        previous
            .models
            .iter()
            .filter(|m| m.kind == kind)
            .cloned()
            .collect()
    };

    let (agy_out, oc_out, codex_live, claude_live) = std::thread::scope(|s| {
        let agy_handle =
            s.spawn(|| run_hidden_cli_stdout(AgentKind::Antigravity, &["models"], agy_profile, proxy));
        let oc_handle =
            s.spawn(|| run_hidden_cli_stdout(AgentKind::OpenCode, &["models"], oc_profile, proxy));

        let codex_dir = codex_profile
            .map(|p| crate::accounts::profile_dir(AgentKind::CodexCli, p))
            .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
            .or_else(|| home.as_ref().map(|h| h.join(".codex")));
        let codex_live = codex_dir
            .as_deref()
            .and_then(|dir| std::fs::read_to_string(dir.join("models_cache.json")).ok())
            .map(|raw| parse_codex_models_cache(&raw))
            .unwrap_or_default();

        let claude_dir = claude_profile
            .map(|p| crate::accounts::profile_dir(AgentKind::ClaudeCode, p))
            .or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from))
            .or_else(|| home.as_ref().map(|h| h.join(".claude")));
        let claude_live = parse_claude_discovered_models(claude_dir.as_deref());

        (
            agy_handle.join().ok().flatten(),
            oc_handle.join().ok().flatten(),
            codex_live,
            claude_live,
        )
    });

    if codex_live.is_empty() {
        push_all(prev_for(AgentKind::CodexCli));
    } else {
        push_all(codex_live);
    }

    let claude_has_catalog = claude_live.iter().any(|m| m.source == "claude-catalog");
    let prev_claude = prev_for(AgentKind::ClaudeCode);
    if !claude_has_catalog && prev_claude.iter().any(|m| m.source == "claude-catalog") {
        push_all(prev_claude);
    } else {
        push_all(claude_live);
    }

    let agy_models = agy_out
        .as_deref()
        .map(parse_agy_models_output)
        .unwrap_or_default();
    if agy_models.is_empty() {
        push_all(prev_for(AgentKind::Antigravity));
    } else {
        push_all(agy_models);
    }

    let oc_models = oc_out
        .as_deref()
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| {
            let connected = read_opencode_connected_providers();
            parse_opencode_models_output(raw, &connected)
        })
        .unwrap_or_default();
    let oc_has_live_cli = oc_models.iter().any(|m| matches!(m.source.as_str(), "opencode-cli" | "opencode-variants"));
    if !oc_has_live_cli {
        push_all(prev_for(AgentKind::OpenCode));
    } else {
        push_all(oc_models);
    }

    let cache = DiscoveredModelsCache {
        synced_at_utc: Utc::now().timestamp(),
        models: merged,
    };
    let _ = save_discovered_cache(&cache);
    cache
}
