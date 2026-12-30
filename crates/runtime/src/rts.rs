//! Regression Test Selection (RTS): maps changed files in `git status` to targeted
//! test/check commands so agents verify only affected modules (5-10x faster, minimal log tokens).

pub mod cargo;

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RtsPlan {
    pub changed_files: Vec<String>,
    pub commands: Vec<String>,
    pub lsp_targets: Vec<String>,
}

fn plan_non_rust_file(norm: &str, cmds: &mut BTreeSet<String>, lsp_targets: &mut BTreeSet<String>) {
    if norm.ends_with(".py") {
        let fname = norm.rsplit('/').next().unwrap_or(norm);
        if fname.starts_with("test_") || fname.ends_with("_test.py") {
            cmds.insert(format!("pytest -q {norm}"));
        } else {
            let py = if cfg!(windows) { "python" } else { "python3" };
            cmds.insert(format!("{py} -m py_compile {norm}"));
        }
    } else if norm.ends_with(".ts") || norm.ends_with(".tsx") {
        cmds.insert("npx --no-install tsc --noEmit".to_string());
    } else if norm.ends_with(".luau") || norm.ends_with(".lua") {
        lsp_targets.insert(norm.to_string());
    }
}

/// Pure file-to-test mapper (no git/cargo I/O). Uses built-in Cockpit rules plus a
/// non-empty Rust fallback (`cargo check --workspace`) so Rust edits never return empty.
pub fn plan_for_files(files: &[String]) -> RtsPlan {
    let mut cmds = BTreeSet::new();
    let mut lsp_targets = BTreeSet::new();
    let mut changed_files = Vec::new();
    let mut unmapped_rust = false;

    for raw in files {
        let norm = cargo::normalize_path_str(raw);
        if norm.is_empty() {
            continue;
        }
        changed_files.push(norm.clone());

        if let Some(rest) = norm.strip_prefix("crates/runtime/src/")
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            let mod_name = stem.split('/').next().unwrap_or(stem);
            if matches!(mod_name, "lib" | "main" | "mod") {
                cmds.insert("cargo test -p orchestrator-runtime --lib".to_string());
            } else {
                cmds.insert(format!("cargo test -p orchestrator-runtime --lib {mod_name}"));
            }
        } else if let Some(rest) = norm.strip_prefix("crates/predictive/src/")
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            let mod_name = stem.split('/').next().unwrap_or(stem);
            if matches!(mod_name, "lib" | "main" | "mod") {
                cmds.insert("cargo test -p cockpit-predictive --lib".to_string());
            } else {
                cmds.insert(format!("cargo test -p cockpit-predictive --lib {mod_name}"));
            }
        } else if let Some(rest) = norm.strip_prefix("crates/core/src/")
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            let mod_name = stem.split('/').next().unwrap_or(stem);
            if matches!(mod_name, "lib" | "main" | "mod") {
                cmds.insert("cargo test -p orchestrator-core --lib".to_string());
            } else {
                cmds.insert(format!("cargo test -p orchestrator-core --lib {mod_name}"));
            }
        } else if norm.starts_with("crates/ui/src/") && norm.ends_with(".rs") {
            cmds.insert("cargo check -p orchestrator-ui".to_string());
        } else if cargo::is_rust_or_cargo_file(&norm) {
            unmapped_rust = true;
        } else {
            plan_non_rust_file(&norm, &mut cmds, &mut lsp_targets);
        }
    }

    if unmapped_rust {
        cmds.insert("cargo check --workspace".to_string());
    }

    RtsPlan {
        changed_files,
        commands: cmds.into_iter().collect(),
        lsp_targets: lsp_targets.into_iter().collect(),
    }
}

/// Workspace-aware file-to-test mapper backed by `cargo metadata` when `root` is inside
/// a Cargo workspace (e.g. Inertia or Cockpit).
pub fn plan_for_files_in(root: &Path, files: &[String]) -> RtsPlan {
    let changed_files: Vec<String> = files
        .iter()
        .map(|f| cargo::normalize_path_str(f))
        .filter(|f| !f.is_empty())
        .collect();

    if let Some(ws) = cargo::load_workspace(root) {
        let mut cmds = cargo::plan_cargo_files(&ws, &changed_files);
        let mut lsp_targets = BTreeSet::new();
        for norm in &changed_files {
            plan_non_rust_file(norm, &mut cmds, &mut lsp_targets);
        }
        return RtsPlan {
            changed_files,
            commands: cmds.into_iter().collect(),
            lsp_targets: lsp_targets.into_iter().collect(),
        };
    }

    plan_for_files(&changed_files)
}

/// Parses `git status --porcelain` lines, preserving both source and destination of renames.
pub fn parse_git_porcelain(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in stdout.lines() {
        if line.len() < 4 {
            continue;
        }
        let path_part = line[3..].trim();
        if let Some((src, dst)) = path_part.rsplit_once(" -> ") {
            let src_n = cargo::normalize_path_str(src);
            let dst_n = cargo::normalize_path_str(dst);
            let same = dst_n == src_n;
            if !src_n.is_empty() {
                out.push(src_n);
            }
            if !dst_n.is_empty() && !same {
                out.push(dst_n);
            }
        } else {
            let p = cargo::normalize_path_str(path_part);
            if !p.is_empty() {
                out.push(p);
            }
        }
    }
    out
}

/// Rebases paths reported relative to `git_root` into paths relative to `workspace_root`.
/// Handles Windows, Linux, and macOS path separators and nested workspaces (e.g. `Agenda-Equipo/inertia`).
pub fn rebase_git_paths(git_root: &str, workspace_root: &str, git_files: &[String]) -> Vec<String> {
    let prefix = cargo::strip_prefix_cross_platform(git_root, workspace_root).unwrap_or_default();
    if prefix.is_empty() {
        return git_files
            .iter()
            .map(|f| cargo::normalize_path_str(f))
            .filter(|f| !f.is_empty())
            .collect();
    }
    let with_slash = format!("{prefix}/");
    git_files
        .iter()
        .filter_map(|raw| {
            let norm = cargo::normalize_path_str(raw);
            if norm.is_empty() {
                return None;
            }
            norm.strip_prefix(&with_slash).map(ToString::to_string)
        })
        .collect()
}

fn git_toplevel(root: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["rev-parse", "--show-toplevel"])
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn select_tests_for_diff(root: &Path) -> Result<RtsPlan, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["status", "--porcelain"])
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("git status failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let git_files = parse_git_porcelain(&stdout);
    let files = if let Some(top) = git_toplevel(root) {
        let root_str = root
            .canonicalize()
            .unwrap_or_else(|_| root.to_path_buf())
            .to_string_lossy()
            .to_string();
        let top_canon = Path::new(&top)
            .canonicalize()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(top);
        rebase_git_paths(&top_canon, &root_str, &git_files)
    } else {
        git_files
    };
    Ok(plan_for_files_in(root, &files))
}

pub fn run_rts(root: &Path) -> Result<String, String> {
    let plan = select_tests_for_diff(root)?;
    if plan.commands.is_empty() && plan.lsp_targets.is_empty() {
        if plan.changed_files.iter().any(|f| cargo::is_rust_or_cargo_file(f)) {
            return Err("RTS FAIL: cambios Rust detectados sin comandos de verificación.".into());
        }
        return Ok("RTS: sin archivos de código modificados para verificar.".into());
    }
    let mut lines = Vec::new();
    let mut all_ok = true;
    for cmd_str in &plan.commands {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", cmd_str]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", cmd_str]);
            c
        };
        cmd.current_dir(root);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                crate::cli_filter::record_compiler_outcome(root, "", true);
                lines.push(format!("[OK] {cmd_str}"));
            }
            Ok(out) => {
                all_ok = false;
                let err = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout).trim(),
                    String::from_utf8_lossy(&out.stderr).trim()
                );
                crate::cli_filter::record_compiler_outcome(root, &err, false);
                let tail: String = err
                    .trim()
                    .chars()
                    .rev()
                    .take(600)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                lines.push(format!("[FAIL] {cmd_str}\n{tail}"));
            }
            Err(e) => {
                all_ok = false;
                lines.push(format!("[ERR] {cmd_str}: {e}"));
            }
        }
    }
    if !plan.lsp_targets.is_empty() {
        lines.push(format!(
            "[LSP] {} archivo(s) Lua/Luau modificados (usa cockpit_lsp diagnostics): {}",
            plan.lsp_targets.len(),
            plan.lsp_targets.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    let header = if all_ok {
        format!("RTS OK ({} comando(s))", plan.commands.len())
    } else {
        format!("RTS FAIL ({} comando(s))", plan.commands.len())
    };
    let report = format!("{header}\n{}", lines.join("\n"));
    if all_ok { Ok(report) } else { Err(report) }
}
