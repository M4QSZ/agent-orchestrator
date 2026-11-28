//! Ciclo de vida de worktrees: creación con `.env`/setup, merge, PR con `gh` y limpieza.

use std::path::Path;
use std::process::Command;

use super::WorktreeInfo;
use super::git::{current_branch, ensure_exclude_entry, git_output, hidden_cmd, is_git_repo, sanitize_slug};

fn bootstrap_worktree_env_and_setup(repo_root: &Path, wt_dir: &Path) {
    // 1. Copia archivos `.env*` locales (máx. 64 KiB) para no romper tests en worktrees aislados.
    const ENV_CANDIDATES: &[&str] = &[".env", ".env.local", ".env.development", ".env.test"];
    for name in ENV_CANDIDATES {
        let src = repo_root.join(name);
        let dst = wt_dir.join(name);
        if src.is_file()
            && !dst.exists()
            && src.metadata().map(|m| m.len() <= 65_536).unwrap_or(false)
        {
            let _ = std::fs::copy(&src, &dst);
        }
    }

    // 2. Comandos opcionales de preparación definidos en `.cockpit/worktree.json`.
    let cfg_path = repo_root.join(".cockpit").join("worktree.json");
    let Ok(raw) = std::fs::read_to_string(&cfg_path) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(cmds) = val.get("setup_commands").and_then(|v| v.as_array()) else {
        return;
    };
    for cmd_str in cmds.iter().filter_map(|v| v.as_str()).take(3) {
        let trimmed = cmd_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        #[cfg(target_os = "windows")]
        let mut cmd = {
            let mut c = Command::new("cmd");
            c.args(["/C", trimmed]);
            c
        };
        #[cfg(not(target_os = "windows"))]
        let mut cmd = {
            let mut c = Command::new("sh");
            c.args(["-c", trimmed]);
            c
        };
        cmd.current_dir(wt_dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let _ = cmd.status();
    }
}

/// Crea un worktree aislado en `<repo_root>/.cockpit-worktrees/<slug>` sobre `cockpit/<slug>`.
/// En repos Rust comparte `<repo_root>/target` para evitar duplicar artefactos de compilación.
pub fn create_worktree(repo_root: &Path, raw_slug: &str) -> Result<WorktreeInfo, String> {
    let root = is_git_repo(repo_root).ok_or_else(|| "Not a git repository".to_string())?;
    let base_branch = current_branch(&root).unwrap_or_else(|| "main".into());
    let base_slug = sanitize_slug(raw_slug);
    let unique_suffix = (chrono::Utc::now().timestamp_millis() & 0xFFFF) as u16;
    let slug = format!("{base_slug}-{unique_suffix:04x}");
    let branch = format!("cockpit/{slug}");
    let wt_dir = root.join(".cockpit-worktrees").join(&slug);
    if let Some(parent) = wt_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    ensure_exclude_entry(&root);

    let wt_str = wt_dir.to_string_lossy().into_owned();
    git_output(&root, &["worktree", "add", &wt_str, "-b", &branch])?;
    bootstrap_worktree_env_and_setup(&root, &wt_dir);

    let shared_cargo_target = root
        .join("Cargo.toml")
        .is_file()
        .then(|| root.join("target"));

    Ok(WorktreeInfo {
        repo_root: root,
        worktree_path: wt_dir,
        branch,
        base_branch,
        shared_cargo_target,
    })
}

/// Hace commit automático de cambios pendientes (si existen) y fusiona `info.branch` en `info.base_branch`.
pub fn merge_into_base(info: &WorktreeInfo) -> Result<String, String> {
    let dirty = git_output(&info.worktree_path, &["status", "--porcelain"]).unwrap_or_default();
    if !dirty.trim().is_empty() {
        git_output(&info.worktree_path, &["add", "-A"])?;
        let msg = format!("cockpit: {}", info.branch);
        git_output(&info.worktree_path, &["commit", "-m", &msg])?;
    }
    git_output(&info.repo_root, &["checkout", &info.base_branch])?;
    let out = git_output(
        &info.repo_root,
        &[
            "merge",
            "--no-ff",
            &info.branch,
            "-m",
            &format!("Merge {} into {}", info.branch, info.base_branch),
        ],
    )?;
    Ok(if out.trim().is_empty() {
        format!("Merged `{}` into `{}`.", info.branch, info.base_branch)
    } else {
        out.trim().to_string()
    })
}

/// Publica `info.branch` en `origin` y abre un Pull Request mediante `gh pr create --fill`.
pub fn create_pr_with_gh(info: &WorktreeInfo, title: &str) -> Result<String, String> {
    let dirty = git_output(&info.worktree_path, &["status", "--porcelain"]).unwrap_or_default();
    if !dirty.trim().is_empty() {
        git_output(&info.worktree_path, &["add", "-A"])?;
        let msg = format!("cockpit: {}", info.branch);
        git_output(&info.worktree_path, &["commit", "-m", &msg])?;
    }
    git_output(&info.worktree_path, &["push", "-u", "origin", &info.branch])?;
    let out = hidden_cmd("gh", &info.worktree_path)
        .args(["pr", "create", "--fill", "--title", title])
        .output()
        .map_err(|e| format!("Failed to run `gh`: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Elimina el directorio del worktree y opcionalmente borra su rama local.
pub fn remove_worktree(info: &WorktreeInfo, delete_branch: bool) -> Result<(), String> {
    let wt_str = info.worktree_path.to_string_lossy().into_owned();
    let _ = git_output(&info.repo_root, &["worktree", "remove", "--force", &wt_str]);
    if info.worktree_path.exists() {
        let _ = std::fs::remove_dir_all(&info.worktree_path);
    }
    let _ = git_output(&info.repo_root, &["worktree", "prune"]);
    if delete_branch {
        let _ = git_output(&info.repo_root, &["branch", "-D", &info.branch]);
    }
    Ok(())
}
