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

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn run_hidden_cli_stdout(kind: AgentKind, args: &[&str]) -> Option<String> {
    let args_vec: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let (program, cmd_args) = resolve_executable_for_pty(kind.executable_name(), &args_vec);
    let mut cmd = std::process::Command::new(&program);
    cmd.args(&cmd_args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env("NO_COLOR", "1")
        .env("CHROME_DEVTOOLS_MCP_NO_USAGE_STATISTICS", "1");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Refresca los modelos en vivo de los cuatro motores y persiste `discovered-models.json`.
pub fn refresh_discovered_models() -> DiscoveredModelsCache {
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

    let (agy_out, oc_out) = std::thread::scope(|s| {
        let agy_handle = s.spawn(|| run_hidden_cli_stdout(AgentKind::Antigravity, &["models"]));
        let oc_handle = s.spawn(|| run_hidden_cli_stdout(AgentKind::OpenCode, &["models"]));

        if let Some(h) = &home {
            let codex_dir = std::env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| h.join(".codex"));
            if let Ok(raw) = std::fs::read_to_string(codex_dir.join("models_cache.json")) {
                push_all(parse_codex_models_cache(&raw));
            }
        }

        let claude_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".claude")));
        push_all(parse_claude_discovered_models(claude_dir.as_deref()));

        (
            agy_handle.join().ok().flatten(),
            oc_handle.join().ok().flatten(),
        )
    });

    let previous = load_discovered_cache();

    let agy_models = agy_out
        .as_deref()
        .map(parse_agy_models_output)
        .unwrap_or_default();
    if agy_models.is_empty() {
        push_all(
            previous
                .models
                .iter()
                .filter(|m| m.kind == AgentKind::Antigravity)
                .cloned()
                .collect(),
        );
    } else {
        push_all(agy_models);
    }

    let oc_models = oc_out
        .as_deref()
        .map(|raw| {
            let connected = read_opencode_connected_providers();
            parse_opencode_models_output(raw, &connected)
        })
        .unwrap_or_default();
    if oc_models.is_empty() {
        push_all(
            previous
                .models
                .iter()
                .filter(|m| m.kind == AgentKind::OpenCode)
                .cloned()
                .collect(),
        );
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
