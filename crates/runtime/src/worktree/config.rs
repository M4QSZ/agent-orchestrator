//! Carga y ejecución de configuración declarativa `cockpit.json` para hooks de worktree.
//!
//! Orden de descubrimiento:
//! 1. `<repo_root>/cockpit.json`
//! 2. `<repo_root>/.cockpit/cockpit.json`
//! 3. `<repo_root>/.cockpit/worktree.json` (legado: `setup_commands`)

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const DEFAULT_ENV_CANDIDATES: &[&str] = &[".env", ".env.local", ".env.development", ".env.test"];
const MAX_COPY_BYTES: u64 = 2 * 1024 * 1024;
const MAX_HOOK_COMMANDS: usize = 6;
const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// Resultado de un comando individual de hook (`runOnWorktreeCreate` / `runOnWorktreeRemove`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HookCommandOutcome {
    pub command: String,
    pub ok: bool,
    pub timed_out: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub summary: String,
}

/// Informe resumido de la preparación de un worktree (`.env`, `copyPaths` y hooks de `cockpit.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeHookReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copied_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<HookCommandOutcome>,
}

/// Configuración resuelta para un repositorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CockpitWorktreeConfig {
    pub source_path: Option<PathBuf>,
    pub copy_env_files: Vec<String>,
    pub copy_paths: Vec<String>,
    pub run_on_create: Vec<String>,
    pub run_on_remove: Vec<String>,
    pub timeout_secs: u64,
}

impl Default for CockpitWorktreeConfig {
    fn default() -> Self {
        Self {
            source_path: None,
            copy_env_files: DEFAULT_ENV_CANDIDATES.iter().map(|s| (*s).to_string()).collect(),
            copy_paths: Vec::new(),
            run_on_create: Vec::new(),
            run_on_remove: Vec::new(),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }
}

fn extract_string_list(val: Option<&serde_json::Value>) -> Vec<String> {
    match val {
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![trimmed.to_string()]
            }
        }
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn pick_list(
    root: &serde_json::Value,
    wt: Option<&serde_json::Value>,
    keys: &[&str],
) -> Option<Vec<String>> {
    for &key in keys {
        if let Some(sub) = wt.and_then(|w| w.get(key)) {
            return Some(extract_string_list(Some(sub)));
        }
        if let Some(top) = root.get(key) {
            return Some(extract_string_list(Some(top)));
        }
    }
    None
}

/// Carga `cockpit.json` (o `.cockpit/cockpit.json` / `.cockpit/worktree.json`) desde `repo_root`.
pub fn load_cockpit_worktree_config(repo_root: &Path) -> CockpitWorktreeConfig {
    let candidates = [
        repo_root.join("cockpit.json"),
        repo_root.join(".cockpit").join("cockpit.json"),
        repo_root.join(".cockpit").join("worktree.json"),
    ];
    let Some(cfg_path) = candidates.into_iter().find(|p| p.is_file()) else {
        return CockpitWorktreeConfig::default();
    };
    let Ok(raw) = std::fs::read_to_string(&cfg_path) else {
        return CockpitWorktreeConfig::default();
    };
    let Ok(root) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return CockpitWorktreeConfig::default();
    };
    let wt = root.get("worktree").filter(|v| v.is_object());

    let copy_env_files = pick_list(&root, wt, &["copyEnvFiles", "copy_env_files"])
        .unwrap_or_else(|| DEFAULT_ENV_CANDIDATES.iter().map(|s| (*s).to_string()).collect());
    let copy_paths = pick_list(&root, wt, &["copyPaths", "copy_paths"]).unwrap_or_default();
    let run_on_create = pick_list(
        &root,
        wt,
        &[
            "runOnWorktreeCreate",
            "run_on_worktree_create",
            "setupCommands",
            "setup_commands",
        ],
    )
    .unwrap_or_default()
    .into_iter()
    .take(MAX_HOOK_COMMANDS)
    .collect();
    let run_on_remove = pick_list(
        &root,
        wt,
        &[
            "runOnWorktreeRemove",
            "run_on_worktree_remove",
            "teardownCommands",
            "teardown_commands",
        ],
    )
    .unwrap_or_default()
    .into_iter()
    .take(MAX_HOOK_COMMANDS)
    .collect();

    let timeout_secs = wt
        .and_then(|w| w.get("timeoutSecs").or_else(|| w.get("timeout_secs")))
        .or_else(|| root.get("timeoutSecs").or_else(|| root.get("timeout_secs")))
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
        .clamp(5, 600);

    CockpitWorktreeConfig {
        source_path: Some(cfg_path),
        copy_env_files,
        copy_paths,
        run_on_create,
        run_on_remove,
        timeout_secs,
    }
}

fn is_safe_relative_path(rel: &str) -> bool {
    let p = Path::new(rel);
    if p.is_absolute() || rel.trim().is_empty() {
        return false;
    }
    p.components().all(|c| matches!(c, Component::Normal(_)))
}

fn copy_safe_file(repo_root: &Path, wt_dir: &Path, rel: &str, max_bytes: u64) -> bool {
    if !is_safe_relative_path(rel) {
        return false;
    }
    let src = repo_root.join(rel);
    let dst = wt_dir.join(rel);
    if !src.is_file() || dst.exists() {
        return false;
    }
    let ok_size = src.metadata().map(|m| m.len() <= max_bytes).unwrap_or(false);
    if !ok_size {
        return false;
    }
    if let Some(parent) = dst.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::copy(&src, &dst).is_ok()
}

fn run_hook_command(
    cmd_str: &str,
    repo_root: &Path,
    wt_dir: &Path,
    branch: &str,
    base_branch: &str,
    timeout: Duration,
) -> HookCommandOutcome {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.arg("/C").raw_arg(cmd_str);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", cmd_str]);
        c
    };
    cmd.current_dir(wt_dir)
        .env("COCKPIT_REPO_ROOT", repo_root)
        .env("COCKPIT_WORKTREE_PATH", wt_dir)
        .env("COCKPIT_WORKTREE_BRANCH", branch)
        .env("COCKPIT_BASE_BRANCH", base_branch)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return HookCommandOutcome {
                command: cmd_str.to_string(),
                ok: false,
                timed_out: false,
                exit_code: None,
                summary: format!("spawn error: {e}"),
            };
        }
    };

    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => break None,
        }
    };

    let mut summary = String::new();
    if let Ok(out) = child.wait_with_output() {
        let merged = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        summary = merged
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(3)
            .collect::<Vec<_>>()
            .join(" | ");
        if summary.chars().count() > 220 {
            summary = summary.chars().take(220).collect::<String>() + "…";
        }
    }

    HookCommandOutcome {
        command: cmd_str.to_string(),
        ok: !timed_out && status.is_some_and(|s| s.success()),
        timed_out,
        exit_code: status.and_then(|s| s.code()),
        summary,
    }
}

/// Copia `.env*`/`copyPaths` y ejecuta los hooks `runOnWorktreeCreate` definidos en `cockpit.json`.
pub fn run_create_hooks(
    repo_root: &Path,
    wt_dir: &Path,
    branch: &str,
    base_branch: &str,
) -> WorktreeHookReport {
    let cfg = load_cockpit_worktree_config(repo_root);
    let mut report = WorktreeHookReport {
        config_path: cfg
            .source_path
            .as_ref()
            .and_then(|p| p.strip_prefix(repo_root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/")),
        copied_files: Vec::new(),
        commands: Vec::new(),
    };

    for rel in &cfg.copy_env_files {
        if copy_safe_file(repo_root, wt_dir, rel, 65_536) {
            report.copied_files.push(rel.clone());
        }
    }
    for rel in &cfg.copy_paths {
        if copy_safe_file(repo_root, wt_dir, rel, MAX_COPY_BYTES) {
            report.copied_files.push(rel.clone());
        }
    }

    let timeout = Duration::from_secs(cfg.timeout_secs);
    for cmd_str in &cfg.run_on_create {
        report.commands.push(run_hook_command(
            cmd_str,
            repo_root,
            wt_dir,
            branch,
            base_branch,
            timeout,
        ));
    }

    report
}

/// Ejecuta los hooks `runOnWorktreeRemove` (si existen) antes de eliminar el directorio del worktree.
pub fn run_remove_hooks(repo_root: &Path, wt_dir: &Path, branch: &str, base_branch: &str) {
    if !wt_dir.is_dir() {
        return;
    }
    let cfg = load_cockpit_worktree_config(repo_root);
    let timeout = Duration::from_secs(cfg.timeout_secs.min(60));
    for cmd_str in &cfg.run_on_remove {
        let _ = run_hook_command(cmd_str, repo_root, wt_dir, branch, base_branch, timeout);
    }
}
