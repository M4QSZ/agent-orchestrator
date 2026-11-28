//! Resumen interactivo de diffs (`+N/-M`) y reversión selectiva de un hunk individual.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::{Command, Stdio};

use super::git::{current_branch, git_output};
use super::{DiffFileStat, WorktreeDiffSummary};

/// Revierte un único hunk de diff unificado en el árbol de trabajo vía `git apply -R --recount`.
pub fn discard_diff_hunk(
    repo_root: &Path,
    rel_path: &str,
    hunk_header: &str,
    hunk_body_lines: &[String],
) -> Result<(), String> {
    let norm = rel_path.replace('\\', "/");
    let norm = norm.trim_start_matches("./");
    if norm.is_empty() || !hunk_header.trim_start().starts_with("@@") {
        return Err("Hunk inválido para descartar.".into());
    }
    let mut patch = format!("--- a/{norm}\n+++ b/{norm}\n{}\n", hunk_header.trim_end());
    for line in hunk_body_lines {
        if line.starts_with('+')
            || line.starts_with('-')
            || line.starts_with(' ')
            || line.starts_with('\\')
        {
            patch.push_str(line);
            patch.push('\n');
        } else {
            patch.push(' ');
            patch.push_str(line);
            patch.push('\n');
        }
    }

    let mut cmd = Command::new("git");
    cmd.current_dir(repo_root)
        .args(["apply", "-R", "--recount", "--whitespace=nowarn", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo lanzar git apply: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write as _;
        stdin
            .write_all(patch.as_bytes())
            .map_err(|e| format!("Error enviando patch a git apply: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Error esperando git apply: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("git apply -R falló (exit {:?})", out.status.code())
        } else {
            stderr
        })
    }
}

/// Calcula el resumen de cambios (`+N/-M` por archivo y extracto acotado) respecto a `base_branch`.
pub fn diff_summary(worktree_path: &Path, base_branch: &str) -> Result<WorktreeDiffSummary, String> {
    let branch = current_branch(worktree_path).unwrap_or_else(|| "HEAD".into());
    let status_out = git_output(worktree_path, &["status", "--porcelain"]).unwrap_or_default();
    let mut status_map = HashMap::<String, String>::new();
    for line in status_out.lines() {
        if line.len() >= 4 {
            let code = line[..2].trim().to_string();
            let path = line[3..].trim().to_string();
            status_map.insert(path, if code.is_empty() { "M".into() } else { code });
        }
    }

    let numstat = git_output(worktree_path, &["diff", "--numstat", base_branch])
        .or_else(|_| git_output(worktree_path, &["diff", "--numstat", "HEAD"]))
        .unwrap_or_default();

    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut total_additions = 0usize;
    let mut total_deletions = 0usize;

    for line in numstat.lines() {
        let mut parts = line.split('\t');
        let (Some(a), Some(d), Some(p)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let add = a.parse::<usize>().unwrap_or(0);
        let del = d.parse::<usize>().unwrap_or(0);
        total_additions += add;
        total_deletions += del;
        let path = p.trim().to_string();
        let st = status_map.get(&path).cloned().unwrap_or_else(|| "M".into());
        seen.insert(path.clone());
        files.push(DiffFileStat {
            path,
            additions: add,
            deletions: del,
            status: st,
        });
    }

    for (path, st) in &status_map {
        if !seen.contains(path) {
            files.push(DiffFileStat {
                path: path.clone(),
                additions: 0,
                deletions: 0,
                status: st.clone(),
            });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let raw_diff = git_output(worktree_path, &["diff", "--no-color", base_branch])
        .or_else(|_| git_output(worktree_path, &["diff", "--no-color", "HEAD"]))
        .unwrap_or_default();
    let diff_excerpt: String = raw_diff.chars().take(8_000).collect();

    Ok(WorktreeDiffSummary {
        branch,
        base_branch: base_branch.to_string(),
        files,
        total_additions,
        total_deletions,
        diff_excerpt,
    })
}
