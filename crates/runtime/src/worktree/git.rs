//! Utilidades base de Git sin consola visible en Windows (`0x0800_0000`) y slugs seguros.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Crea un `Command` con `cwd` y bandera `CREATE_NO_WINDOW` en Windows.
pub(super) fn hidden_cmd(program: &str, cwd: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Ejecuta `git <args>` en `cwd` y devuelve `stdout` o el mensaje de error combinado.
pub(super) fn git_output(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = hidden_cmd("git", cwd)
        .args(args)
        .output()
        .map_err(|e| format!("Failed to run git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}

/// Devuelve la raíz del repositorio Git que contiene `dir`, o `None` si no pertenece a ninguno.
pub fn is_git_repo(dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    let root = git_output(dir, &["rev-parse", "--show-toplevel"]).ok()?;
    let trimmed = root.trim();
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

/// Devuelve el nombre de la rama actual si `HEAD` no está desacoplado.
pub fn current_branch(repo_root: &Path) -> Option<String> {
    let out = git_output(repo_root, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    let b = out.trim();
    (!b.is_empty() && b != "HEAD").then(|| b.to_string())
}

/// Normaliza un título libre a un slug corto válido para ramas y carpetas de worktree.
pub fn sanitize_slug(raw: &str) -> String {
    let mut s: String = raw
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let trimmed = s.trim_matches('-');
    let short: String = trimmed.chars().take(28).collect();
    if short.is_empty() {
        format!("task-{}", chrono::Utc::now().timestamp() % 100_000)
    } else {
        short
    }
}

/// Registra `.cockpit-worktrees/` en `.git/info/exclude` sin ensuciar `.gitignore`.
pub(super) fn ensure_exclude_entry(repo_root: &Path) {
    let exclude = repo_root.join(".git").join("info").join("exclude");
    if let Ok(mut raw) = std::fs::read_to_string(&exclude) {
        if !raw.lines().any(|l| l.trim() == ".cockpit-worktrees/") {
            if !raw.ends_with('\n') {
                raw.push('\n');
            }
            raw.push_str(".cockpit-worktrees/\n");
            let _ = std::fs::write(&exclude, raw);
        }
    }
}
