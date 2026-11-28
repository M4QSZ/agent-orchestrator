//! Ejecución determinista de `git bisect` en un worktree temporal aislado (0 tokens LLM).

use std::path::Path;

use super::BisectReport;
use super::git::{ensure_exclude_entry, git_output, hidden_cmd, is_git_repo};

/// Aísla en `O(log N)` pasos el commit exacto de una regresión usando un worktree temporal
/// bajo `.cockpit-worktrees/` sin tocar nunca el árbol de trabajo principal del usuario.
pub fn bisect_in_worktree(
    repo_root: &Path,
    good_rev: &str,
    bad_rev: &str,
    test_cmd: &str,
) -> Result<BisectReport, String> {
    if good_rev.trim().is_empty() || bad_rev.trim().is_empty() || test_cmd.trim().is_empty() {
        return Err("good_rev, bad_rev, and test_cmd are required".into());
    }
    let root = is_git_repo(repo_root).ok_or_else(|| "Not a git repository".to_string())?;
    let unique = (chrono::Utc::now().timestamp_millis() & 0xFFFF_FFFF) as u32;
    let wt_dir = root
        .join(".cockpit-worktrees")
        .join(format!("bisect-{unique:08x}"));
    if let Some(parent) = wt_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    ensure_exclude_entry(&root);

    let wt_str = wt_dir.to_string_lossy().into_owned();
    git_output(
        &root,
        &["worktree", "add", "--detach", &wt_str, bad_rev.trim()],
    )?;

    struct Cleanup<'a>(&'a Path, &'a Path);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = git_output(self.1, &["bisect", "reset"]);
            let s = self.1.to_string_lossy().into_owned();
            let _ = git_output(self.0, &["worktree", "remove", "--force", &s]);
            if self.1.exists() {
                let _ = std::fs::remove_dir_all(self.1);
            }
            let _ = git_output(self.0, &["worktree", "prune"]);
        }
    }
    let _cleanup = Cleanup(&root, &wt_dir);

    let mut bisect_out =
        git_output(&wt_dir, &["bisect", "start", bad_rev.trim(), good_rev.trim()])?;
    let mut culprit_commit: Option<String> = None;

    for _step in 0..32 {
        if let Some(sha) = bisect_out.lines().find_map(|line| {
            line.strip_suffix(" is the first bad commit")
                .map(|s| s.trim().to_string())
        }) {
            culprit_commit = Some(sha);
            break;
        }
        let mut probe = if cfg!(windows) {
            let mut c = hidden_cmd("cmd", &wt_dir);
            c.args(["/C", test_cmd.trim()]);
            c
        } else {
            let mut c = hidden_cmd("sh", &wt_dir);
            c.args(["-c", test_cmd.trim()]);
            c
        };
        if root.join("Cargo.toml").is_file() {
            probe.env("CARGO_TARGET_DIR", root.join("target"));
        }
        let status = probe
            .output()
            .map_err(|e| format!("Failed to run bisect test command: {e}"))?
            .status;
        let verdict = if status.success() { "good" } else { "bad" };
        bisect_out = git_output(&wt_dir, &["bisect", verdict])?;
    }

    let culprit_commit = culprit_commit
        .or_else(|| {
            bisect_out.lines().find_map(|line| {
                line.strip_suffix(" is the first bad commit")
                    .map(|s| s.trim().to_string())
            })
        })
        .or_else(|| {
            git_output(&wt_dir, &["rev-parse", "refs/bisect/bad"])
                .ok()
                .map(|s| s.trim().to_string())
        })
        .ok_or_else(|| format!("Could not determine first bad commit: {}", bisect_out.trim()))?;

    let subject = git_output(&root, &["show", "-s", "--format=%s", &culprit_commit])
        .unwrap_or_default()
        .trim()
        .to_string();
    let files_changed: Vec<String> = git_output(
        &root,
        &["show", "--pretty=format:", "--name-only", &culprit_commit],
    )
    .unwrap_or_default()
    .lines()
    .map(str::trim)
    .filter(|l| !l.is_empty())
    .map(str::to_string)
    .collect();
    let raw_diff =
        git_output(&root, &["show", "--no-color", "--format=", &culprit_commit]).unwrap_or_default();
    let diff_excerpt: String = raw_diff.chars().take(4_000).collect();

    Ok(BisectReport {
        culprit_commit,
        subject,
        files_changed,
        diff_excerpt,
    })
}
