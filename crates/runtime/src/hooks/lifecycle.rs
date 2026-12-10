//! Carga y ejecución de hooks de ciclo de vida definidos en `.cockpit/hooks.json`,
//! protegidos por Workspace Trust y sandbox multiplataforma a nivel de SO.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::glob::glob_matches;
use super::handlers::{HookEvent, LifecycleHook, run_lifecycle_hooks};
use super::sandbox::{SandboxPolicy, run_sandboxed_command, shell_quote_arg};
use super::trust::is_workspace_trusted_for_execution;

/// Configuración raíz de `.cockpit/hooks.json` (retrocompatible + ciclo de vida completo 2026).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HooksConfig {
    #[serde(default)]
    pub pre_tool_use: Vec<PreToolRule>,
    #[serde(default)]
    pub on_file_edit: Vec<FileEditHook>,
    #[serde(default)]
    pub session_start: Vec<LifecycleHook>,
    #[serde(default)]
    pub pre_tool_use_hooks: Vec<LifecycleHook>,
    #[serde(default)]
    pub post_tool_use: Vec<LifecycleHook>,
    #[serde(default)]
    pub permission_request: Vec<LifecycleHook>,
    #[serde(default)]
    pub pre_compact: Vec<LifecycleHook>,
    #[serde(default)]
    pub subagent_start: Vec<LifecycleHook>,
    #[serde(default)]
    pub subagent_stop: Vec<LifecycleHook>,
    #[serde(default)]
    pub stop: Vec<LifecycleHook>,
}

impl HooksConfig {
    /// Indica si la configuración contiene al menos un comando de shell o webhook HTTP ejecutable.
    pub fn has_executable_hooks(&self) -> bool {
        if self.on_file_edit.iter().any(|h| !h.command.trim().is_empty()) {
            return true;
        }
        [
            &self.session_start,
            &self.pre_tool_use_hooks,
            &self.post_tool_use,
            &self.permission_request,
            &self.pre_compact,
            &self.subagent_start,
            &self.subagent_stop,
            &self.stop,
        ]
        .into_iter()
        .any(|list| list.iter().any(LifecycleHook::is_executable))
    }

    pub fn hooks_for_event(&self, event: HookEvent) -> &[LifecycleHook] {
        match event {
            HookEvent::SessionStart => &self.session_start,
            HookEvent::PreToolUse => &self.pre_tool_use_hooks,
            HookEvent::PostToolUse => &self.post_tool_use,
            HookEvent::PermissionRequest => &self.permission_request,
            HookEvent::PreCompact => &self.pre_compact,
            HookEvent::SubagentStart => &self.subagent_start,
            HookEvent::SubagentStop => &self.subagent_stop,
            HookEvent::Stop => &self.stop,
        }
    }
}

/// Regla evaluada antes de ejecutar una herramienta MCP o de sistema.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreToolRule {
    /// Nombre de herramienta o `"*"` para todas.
    #[serde(default = "default_star")]
    pub tool: String,
    /// Subcadena (sin distinguir mayúsculas) a bloquear en los argumentos serializados.
    #[serde(default)]
    pub block_pattern: String,
    /// Patrón glob opcional evaluado sobre `args.path` (ej. `"**/.env*"`).
    #[serde(default)]
    pub block_glob: Option<String>,
    /// Motivo legible mostrado al agente al bloquear la acción.
    #[serde(default)]
    pub reason: Option<String>,
}

/// Comando ejecutado automáticamente tras editar un archivo coincidente con `glob`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEditHook {
    /// Patrón glob sobre la ruta relativa del archivo editado (ej. `"**/*.rs"`).
    pub glob: String,
    /// Plantilla de comando donde `{file}` se sustituye por la ruta editada.
    pub command: String,
}

fn default_star() -> String {
    "*".to_string()
}

/// Lee `.cockpit/hooks.json` del proyecto o devuelve una configuración vacía si no existe.
pub fn load_hooks(project_root: &Path) -> HooksConfig {
    let path = project_root.join(".cockpit").join("hooks.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Evalúa las reglas `pre_tool_use` y handlers `PreToolUse` de `.cockpit/hooks.json`.
pub fn check_pre_tool_use(
    project_root: &Path,
    tool_name: &str,
    args: &serde_json::Value,
) -> Result<(), String> {
    let cfg = load_hooks(project_root);
    if !cfg.pre_tool_use.is_empty() {
        let serialized_low = args.to_string().to_ascii_lowercase();
        let arg_path = args
            .get("path")
            .and_then(|v| v.as_str())
            .map(|raw| {
                let p = Path::new(raw);
                p.strip_prefix(project_root)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .unwrap_or_default();

        for rule in cfg.pre_tool_use {
            let tool_ok = rule.tool.trim() == "*" || rule.tool.eq_ignore_ascii_case(tool_name);
            if !tool_ok {
                continue;
            }
            let pattern_hit = !rule.block_pattern.trim().is_empty()
                && serialized_low.contains(&rule.block_pattern.trim().to_ascii_lowercase());
            let glob_hit = rule
                .block_glob
                .as_deref()
                .filter(|g| !g.trim().is_empty())
                .is_some_and(|g| !arg_path.is_empty() && glob_matches(g, &arg_path));
            if pattern_hit || glob_hit {
                let why = rule
                    .reason
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Bloqueado por `.cockpit/hooks.json` (PreToolUse)");
                return Err(format!("Hook PreToolUse bloqueó `{tool_name}`: {why}"));
            }
        }
    }
    if !cfg.pre_tool_use_hooks.is_empty() {
        let outcome = run_lifecycle_hooks(project_root, HookEvent::PreToolUse, tool_name, args);
        if let Some(reason) = outcome.blocked {
            return Err(reason);
        }
    }
    Ok(())
}

/// Ejecuta los hooks `on_file_edit` coincidentes bajo Workspace Trust + sandbox del SO.
pub fn run_on_file_edit(project_root: &Path, edited_file: &Path) -> Option<String> {
    let cfg = load_hooks(project_root);
    if cfg.on_file_edit.is_empty() {
        return None;
    }
    if !is_workspace_trusted_for_execution(project_root) {
        return Some(
            "[Hooks OnFileEdit omitidos por Workspace Trust — ejecuta `/trust` para aprobar `.cockpit/hooks.json`]"
                .to_string(),
        );
    }
    let rel = edited_file
        .strip_prefix(project_root)
        .unwrap_or(edited_file)
        .to_string_lossy()
        .replace('\\', "/");
    let file_str = edited_file.to_string_lossy().to_string();
    let mut notes = Vec::new();
    for hook in cfg.on_file_edit.into_iter().take(4) {
        if !glob_matches(&hook.glob, &rel) {
            continue;
        }
        let cmd_line = if hook.command.contains("{file}") {
            let quoted_file = match shell_quote_arg(&file_str) {
                Ok(q) => q,
                Err(e) => {
                    notes.push(format!("✗ `{}` ({e})", hook.command));
                    continue;
                }
            };
            hook.command
                .replace("\"{file}\"", &quoted_file)
                .replace("'{file}'", &quoted_file)
                .replace("{file}", &quoted_file)
        } else {
            hook.command.clone()
        };
        if cmd_line.trim().is_empty() {
            continue;
        }
        match run_sandboxed_command(
            project_root,
            &cmd_line,
            &[
                ("COCKPIT_HOOK_EVENT", "on_file_edit"),
                ("COCKPIT_EDITED_FILE", &file_str),
            ],
            SandboxPolicy::default(),
        ) {
            Ok(out) if out.success() => notes.push(format!("✓ `{}`", hook.command)),
            Ok(out) => {
                let first: String = if out.timed_out {
                    "timeout sandbox".to_string()
                } else {
                    out.stderr
                        .trim()
                        .lines()
                        .next()
                        .unwrap_or("exit != 0")
                        .chars()
                        .take(90)
                        .collect()
                };
                notes.push(format!("✗ `{}` ({first})", hook.command));
            }
            Err(e) => notes.push(format!("✗ `{}` ({e})", hook.command)),
        }
    }
    (!notes.is_empty()).then(|| format!("[Hooks OnFileEdit: {}]", notes.join(" · ")))
}
