//! Motor de ciclo de vida completo para hooks `.cockpit/hooks.json`:
//! eventos `SessionStart`, `PreToolUse`, `PostToolUse`, `PermissionRequest`,
//! `PreCompact`, `SubagentStart`, `SubagentStop` y `Stop`, con handlers
//! `command` (sandboxed), `http` (webhook), `mcp`, `block` y `note`.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

static MCP_HOOK_DEPTH: AtomicU32 = AtomicU32::new(0);

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::glob::glob_matches;
use super::lifecycle::load_hooks;
use super::sandbox::{SandboxPolicy, run_sandboxed_command, shell_quote_arg};
use super::trust::is_workspace_trusted_for_execution;

/// Eventos de ciclo de vida soportados por el motor de hooks de Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEvent {
    SessionStart,
    PreToolUse,
    PostToolUse,
    PermissionRequest,
    PreCompact,
    SubagentStart,
    SubagentStop,
    Stop,
}

impl HookEvent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SessionStart => "session_start",
            Self::PreToolUse => "pre_tool_use",
            Self::PostToolUse => "post_tool_use",
            Self::PermissionRequest => "permission_request",
            Self::PreCompact => "pre_compact",
            Self::SubagentStart => "subagent_start",
            Self::SubagentStop => "subagent_stop",
            Self::Stop => "stop",
        }
    }
}

/// Handler genérico configurado para cualquiera de los eventos del ciclo de vida.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleHook {
    /// Filtro por nombre de herramienta o patrón glob (`"*"` por defecto).
    #[serde(default = "default_star")]
    pub matcher: String,
    /// Tipo de handler: `"command"` | `"http"` | `"mcp"` | `"block"` | `"note"`.
    #[serde(rename = "type", default = "default_command_type")]
    pub kind: String,
    /// Comando de shell (para `type = "command"`).
    #[serde(default)]
    pub command: Option<String>,
    /// URL de webhook HTTP(S) (para `type = "http"`).
    #[serde(default)]
    pub url: Option<String>,
    /// Nombre de herramienta MCP (para `type = "mcp"`).
    #[serde(default)]
    pub tool: Option<String>,
    /// Argumentos JSON opcionales para `type = "mcp"` (por defecto recibe el payload del evento).
    #[serde(default)]
    pub args: Option<Value>,
    /// Mensaje o razón (para `block`/`note`).
    #[serde(default)]
    pub message: Option<String>,
    /// Permite red al comando sandboxed (default `false`).
    #[serde(default)]
    pub allow_network: bool,
    /// Timeout personalizado en ms (default `15000`).
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

impl LifecycleHook {
    pub fn is_executable(&self) -> bool {
        matches!(
            self.kind.trim().to_ascii_lowercase().as_str(),
            "command" | "http" | "mcp"
        )
    }
}

fn default_star() -> String {
    "*".to_string()
}

fn default_command_type() -> String {
    "command".to_string()
}

/// Resultado agregado de evaluar todos los hooks registrados para un evento.
#[derive(Debug, Clone, Default)]
pub struct HookOutcome {
    pub blocked: Option<String>,
    pub notes: Vec<String>,
    pub untrusted_skipped: usize,
}

impl HookOutcome {
    pub fn format_notes(&self) -> Option<String> {
        let mut parts = self.notes.clone();
        if self.untrusted_skipped > 0 {
            parts.push(format!(
                "{} hook(s) omitido(s) por Workspace Trust (ejecuta `/trust` para aprobar `.cockpit/hooks.json`)",
                self.untrusted_skipped
            ));
        }
        (!parts.is_empty()).then(|| format!("[Hooks: {}]", parts.join(" · ")))
    }
}

/// Ejecuta los hooks configurados para `event` en `.cockpit/hooks.json`, respetando Workspace Trust y sandbox.
pub fn run_lifecycle_hooks(
    project_root: &Path,
    event: HookEvent,
    matcher_target: &str,
    payload: &Value,
) -> HookOutcome {
    let cfg = load_hooks(project_root);
    let hooks = cfg.hooks_for_event(event);
    if hooks.is_empty() {
        return HookOutcome::default();
    }
    let trusted = is_workspace_trusted_for_execution(project_root);
    let mut outcome = HookOutcome::default();
    let payload_str: String = payload.to_string().chars().take(4_000).collect();

    for hook in hooks.iter().take(6) {
        if !matches_target(&hook.matcher, matcher_target) {
            continue;
        }
        let kind = hook.kind.trim().to_ascii_lowercase();
        match kind.as_str() {
            "block" => {
                let reason = hook
                    .message
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Bloqueado por hook declarativo en `.cockpit/hooks.json`");
                outcome.blocked = Some(format!("Hook {} bloqueó `{matcher_target}`: {reason}", event.as_str()));
                return outcome;
            }
            "note" => {
                if let Some(msg) = hook.message.as_deref().filter(|s| !s.trim().is_empty()) {
                    outcome.notes.push(msg.trim().to_string());
                }
            }
            "mcp" => {
                if !trusted {
                    outcome.untrusted_skipped += 1;
                    continue;
                }
                let Some(tool) = hook.tool.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                if MCP_HOOK_DEPTH.fetch_add(1, Ordering::AcqRel) > 0 {
                    MCP_HOOK_DEPTH.fetch_sub(1, Ordering::AcqRel);
                    outcome.notes.push(format!("mcp:{tool} omitido (recursión)"));
                    continue;
                }
                let tool_args = hook.args.clone().unwrap_or_else(|| payload.clone());
                let res = crate::mcp_server::call_tool_from_hook(tool, &tool_args);
                MCP_HOOK_DEPTH.fetch_sub(1, Ordering::AcqRel);
                let is_err = res.get("isError").and_then(Value::as_bool).unwrap_or(false);
                let txt = res["content"][0]["text"].as_str().unwrap_or("");
                let first = first_line_or(txt, "", if is_err { "error" } else { "ok" });
                if let Ok(val) = serde_json::from_str::<Value>(txt)
                    && val.get("block").and_then(Value::as_bool) == Some(true)
                {
                    let why = val
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("Bloqueado por hook MCP");
                    outcome.blocked = Some(format!("Hook mcp:{tool} bloqueó `{matcher_target}`: {why}"));
                    return outcome;
                }
                if is_err {
                    outcome.notes.push(format!("✗ mcp:{tool} ({first})"));
                } else {
                    outcome.notes.push(format!("✓ mcp:{tool}: {first}"));
                }
            }
            "command" => {
                if !trusted {
                    outcome.untrusted_skipped += 1;
                    continue;
                }
                let Some(cmd_tpl) = hook.command.as_deref().filter(|s| !s.trim().is_empty()) else {
                    continue;
                };
                let cmd_line = if cmd_tpl.contains("{target}") {
                    let quoted_target = match shell_quote_arg(matcher_target) {
                        Ok(q) => q,
                        Err(e) => {
                            outcome.notes.push(format!("✗ `{cmd_tpl}` ({e})"));
                            continue;
                        }
                    };
                    cmd_tpl
                        .replace("\"{target}\"", &quoted_target)
                        .replace("'{target}'", &quoted_target)
                        .replace("{target}", &quoted_target)
                        .replace("{event}", event.as_str())
                } else {
                    cmd_tpl.replace("{event}", event.as_str())
                };
                let policy = SandboxPolicy {
                    timeout_ms: hook.timeout_ms.unwrap_or(15_000),
                    allow_network: hook.allow_network,
                    ..SandboxPolicy::default()
                };
                let env = [
                    ("COCKPIT_HOOK_EVENT", event.as_str()),
                    ("COCKPIT_HOOK_TARGET", matcher_target),
                    ("COCKPIT_HOOK_PAYLOAD", payload_str.as_str()),
                ];
                match run_sandboxed_command(project_root, &cmd_line, &env, policy) {
                    Ok(out) if out.status_code == 2 => {
                        // Convención estándar 2026 (Claude Code): exit 2 bloquea la acción con stderr.
                        let why = first_line_or(&out.stderr, &out.stdout, "Bloqueado por hook (exit 2)");
                        outcome.blocked = Some(format!("Hook {} bloqueó `{matcher_target}`: {why}", event.as_str()));
                        return outcome;
                    }
                    Ok(out) if out.success() => {
                        let first = first_line_or(&out.stdout, "", "");
                        if !first.is_empty() {
                            outcome.notes.push(format!("✓ {first}"));
                        }
                    }
                    Ok(out) => {
                        let why = if out.timed_out {
                            "timeout sandbox".to_string()
                        } else {
                            first_line_or(&out.stderr, &out.stdout, "exit != 0")
                        };
                        outcome.notes.push(format!("✗ `{cmd_tpl}` ({why})"));
                    }
                    Err(e) => outcome.notes.push(format!("✗ `{cmd_tpl}` ({e})")),
                }
            }
            "http" => {
                if !trusted {
                    outcome.untrusted_skipped += 1;
                    continue;
                }
                let Some(url) = hook.url.as_deref().filter(|u| {
                    u.starts_with("http://") || u.starts_with("https://")
                }) else {
                    continue;
                };
                if let Err(reason) = crate::http_client::is_safe_public_url(url) {
                    outcome.notes.push(format!("✗ webhook bloqueado ({reason})"));
                    continue;
                }
                let body = serde_json::json!({
                    "event": event.as_str(),
                    "target": matcher_target,
                    "payload": payload,
                });
                let body_bytes = serde_json::to_vec(&body).unwrap_or_default();
                let timeout_secs = (hook.timeout_ms.unwrap_or(3_000).clamp(500, 10_000)).div_ceil(1000);
                let mut req =
                    crate::http_client::HttpRequest::post(url, &body_bytes, "application/json");
                req.allow_http = true;
                req.timeout_secs = timeout_secs;
                req.connect_timeout_secs = timeout_secs.min(5);
                req.max_bytes = 64 * 1024;
                match crate::http_client::send(&req) {
                    Ok(resp) => {
                        let txt = resp.text_lossy();
                        if let Ok(val) = serde_json::from_str::<Value>(&txt)
                            && val.get("block").and_then(Value::as_bool) == Some(true)
                        {
                            let why = val
                                .get("reason")
                                .and_then(Value::as_str)
                                .unwrap_or("Bloqueado por webhook HTTP");
                            outcome.blocked = Some(format!("Hook webhook bloqueó `{matcher_target}`: {why}"));
                            return outcome;
                        }
                        outcome.notes.push(format!("✓ webhook {}", event.as_str()));
                    }
                    Err(e) => outcome.notes.push(format!("✗ webhook ({e})")),
                }
            }
            _ => {}
        }
    }
    outcome
}

fn matches_target(matcher: &str, target: &str) -> bool {
    let m = matcher.trim();
    m.is_empty() || m == "*" || m.eq_ignore_ascii_case(target) || glob_matches(m, target)
}

fn first_line_or(primary: &str, secondary: &str, fallback: &str) -> String {
    let src = if !primary.trim().is_empty() {
        primary
    } else if !secondary.trim().is_empty() {
        secondary
    } else {
        fallback
    };
    src.trim().lines().next().unwrap_or(fallback).chars().take(120).collect()
}
