//! Integración `PreToolUse` nativa para Claude Code (`orchestrator-ui --claude-hook`).

use std::io::Read as _;
use std::path::PathBuf;

use super::shims::should_filter_cli_command;

fn split_simple_shell_command(cmd: &str) -> Option<Vec<String>> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.contains('\r') {
        return None;
    }
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                cur.push(c);
            }
            continue;
        }
        if in_double {
            if c == '"' {
                in_double = false;
            } else if c == '`' || (c == '$' && matches!(chars.peek(), Some('(' | '{'))) {
                return None;
            } else if c == '\\' {
                if let Some(next) = chars.next() {
                    cur.push(next);
                } else {
                    return None;
                }
            } else {
                cur.push(c);
            }
            continue;
        }
        match c {
            '\'' => in_single = true,
            '"' => in_double = true,
            '|' | '&' | ';' | '>' | '<' | '`' | '$' | '(' | ')' => return None,
            ch if ch.is_whitespace() => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if in_single || in_double {
        return None;
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    (!tokens.is_empty()).then_some(tokens)
}

/// Reescribe un comando Bash simple (o `cd <dir> && <cmd>` / `<cmd> 2>&1`) para pasar por `cockpit --filter-exec`.
pub fn rewrite_bash_command_for_filter(cmd: &str, exe_path: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() || trimmed.contains("--filter-exec") {
        return None;
    }
    // Support common safe `cd <dir> && <cmd>` prefix and trailing `2>&1` redirection.
    let (prefix_cd, core_with_redir) = if let Some((left, right)) = trimmed.split_once("&&") {
        let left_t = left.trim();
        let left_toks = split_simple_shell_command(left_t)?;
        if left_toks.first().map(String::as_str) != Some("cd") || left_toks.len() != 2 {
            return None;
        }
        (Some(left_t), right.trim())
    } else {
        (None, trimmed)
    };
    let (core_cmd, suffix_redir) = if let Some(stripped) = core_with_redir.strip_suffix("2>&1") {
        (stripped.trim_end(), " 2>&1")
    } else {
        (core_with_redir, "")
    };
    let tokens = split_simple_shell_command(core_cmd)?;
    let (prog, rest) = tokens.split_first()?;
    if prog.contains('=')
        || prog.to_ascii_lowercase().contains("orchestrator-ui")
        || prog.eq_ignore_ascii_case("cockpit")
        || !should_filter_cli_command(prog, rest)
    {
        return None;
    }
    let exe_slash = exe_path.replace('\\', "/");
    let wrapped = format!("\"{exe_slash}\" --filter-exec {core_cmd}{suffix_redir}");
    Some(match prefix_cd {
        Some(cd_part) => format!("{cd_part} && {wrapped}"),
        None => wrapped,
    })
}

/// Procesa el JSON de entrada `PreToolUse` de Claude Code y devuelve `updatedInput` si aplica.
pub fn build_claude_pre_tool_response(
    hook_input: &serde_json::Value,
    exe_path: &str,
) -> Option<serde_json::Value> {
    let tool_name = hook_input
        .get("tool_name")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if !tool_name.eq_ignore_ascii_case("bash") {
        return None;
    }
    let input_obj = hook_input.get("tool_input")?.as_object()?;
    let cmd_str = input_obj.get("command").and_then(|v| v.as_str())?;
    let rewritten = rewrite_bash_command_for_filter(cmd_str, exe_path)?;

    let mut updated_input = input_obj.clone();
    updated_input.insert("command".into(), serde_json::Value::String(rewritten));

    Some(serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "updatedInput": serde_json::Value::Object(updated_input)
        }
    }))
}

/// Construye respuesta `PreToolUse` de denegación explícita para Claude Code.
pub fn build_claude_pre_tool_deny_response(reason: &str) -> serde_json::Value {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason
        }
    })
}

/// Genera un archivo aislado `claude-hooks.json` para `--settings` de Claude Code.
pub fn ensure_claude_settings_hook() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_string_lossy().to_ascii_lowercase();
    if !(stem.contains("orchestrator-ui") || stem == "cockpit" || stem == "cockpit-mcp")
        || !exe.is_file()
    {
        return None;
    }
    // Prefer lightweight headless `cockpit-mcp` over the full GPUI binary on every Bash PreToolUse call.
    let mcp_name = if cfg!(windows) {
        "cockpit-mcp.exe"
    } else {
        "cockpit-mcp"
    };
    let hook_exe = exe
        .parent()
        .map(|p| p.join(mcp_name))
        .filter(|p| p.is_file())
        .or_else(|| {
            let stable = crate::skills::app_data_dir().join("bin").join(mcp_name);
            stable.is_file().then_some(stable)
        })
        .unwrap_or(exe);
    let path = crate::skills::app_data_dir().join("claude-hooks.json");
    let exe_str = hook_exe.to_string_lossy().replace('\\', "/");
    let cmd_str = format!("\"{exe_str}\" --claude-hook");
    let payload = serde_json::json!({
        "hooks": {
            "PreToolUse": [
                {
                    "matcher": "Bash",
                    "hooks": [
                        {
                            "type": "command",
                            "command": cmd_str,
                            "timeout": 100
                        }
                    ]
                }
            ]
        }
    });
    if let Ok(bytes) = serde_json::to_vec_pretty(&payload) {
        let _ = crate::workspace_state::atomic_write_bytes(&path, &bytes);
        return Some(path);
    }
    None
}

/// Punto de entrada CLI `orchestrator-ui --claude-hook` leyendo el evento JSON desde stdin.
pub fn run_claude_pre_tool_hook() -> i32 {
    let mut stdin_raw = String::new();
    if std::io::stdin().read_to_string(&mut stdin_raw).is_err() || stdin_raw.trim().is_empty() {
        return 0;
    }
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdin_raw) else {
        return 0;
    };
    let Ok(exe) = std::env::current_exe() else {
        return 0;
    };

    // Aprobación interactiva por comando (PC + móvil 4G) cuando está habilitada.
    let approval_mode = std::env::var("COCKPIT_INTERACTIVE_APPROVAL")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if matches!(approval_mode.as_str(), "1" | "high" | "all")
        && val
            .get("tool_name")
            .and_then(|v| v.as_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("bash"))
        && let Some(cmd_str) = val
            .get("tool_input")
            .and_then(|o| o.get("command"))
            .and_then(|v| v.as_str())
    {
        let (risk, reason) = crate::approvals::classify_command_risk(cmd_str);
        let needs_prompt = match approval_mode.as_str() {
            "all" => risk != crate::approvals::CommandRisk::Safe,
            _ => risk == crate::approvals::CommandRisk::High,
        };
        if needs_prompt {
            let cwd = val
                .get("cwd")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let dec = crate::approvals::request_and_wait_approval(
                cmd_str,
                cwd,
                "Claude",
                std::time::Duration::from_secs(90),
            );
            if !dec.is_allowed() {
                let deny = build_claude_pre_tool_deny_response(&format!(
                    "Comando bloqueado en Cockpit ({reason})."
                ));
                println!("{deny}");
                return 0;
            }
        }
    }

    #[cfg(target_os = "windows")]
    let filter_exe = super::shims::locate_windows_cli_shim_exe(&exe)
        .filter(|p| super::shims::binary_supports_cli_shims(p))
        .unwrap_or(exe);
    #[cfg(not(target_os = "windows"))]
    let filter_exe = exe;
    let exe_str = filter_exe.to_string_lossy();
    if let Some(out) = build_claude_pre_tool_response(&val, &exe_str) {
        println!("{out}");
    }
    0
}
