//! Cross-platform Git Sync for `/skills`, rules & compiled flows
//! + Lightweight Spec-Driven Scaffold (`/spec`).
//!
//! Keeps skills, rules, and deterministic flows synchronized across Windows, macOS,
//! and Linux machines using standard `git` without visible consoles.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::workspace_state::atomic_write_bytes;

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("git error: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}

/// Resolves Cockpit's cross-platform user sync directory (`%LOCALAPPDATA%\agent-orchestrator\sync`
/// on Windows or `~/.config/agent-orchestrator/sync` on Linux/macOS).
pub fn default_sync_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("agent-orchestrator")
            .join("sync")
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("agent-orchestrator")
            .join("sync")
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> usize {
    let mut copied = 0usize;
    let Ok(rd) = std::fs::read_dir(src) else {
        return 0;
    };
    let _ = std::fs::create_dir_all(dst);
    for entry in rd.flatten() {
        let name = entry.file_name();
        if name == ".git" || name.to_string_lossy().eq_ignore_ascii_case("hooks.json") {
            continue;
        }
        let s = entry.path();
        let d = dst.join(&name);
        if s.is_dir() {
            copied += copy_dir_recursive(&s, &d);
        } else if s.is_file() && std::fs::copy(&s, &d).is_ok() {
            copied += 1;
        }
    }
    copied
}

fn validate_sync_remote_url(raw: &str) -> Result<&str, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("Empty remote_url".into());
    }
    if url.starts_with('-') {
        return Err("Invalid remote_url: cannot start with `-`.".into());
    }
    if url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("Invalid remote_url: contains whitespace or control characters.".into());
    }
    if !(url.starts_with("https://") || url.starts_with("ssh://") || url.starts_with("git@")) {
        return Err(
            "Invalid remote_url: only `https://`, `ssh://`, and `git@` remotes are allowed.".into(),
        );
    }
    Ok(url)
}

/// Initializes a Git sync repo at `sync_dir` (optionally setting `origin` to `remote_url`).
pub fn init_sync_repo(sync_dir: &Path, remote_url: Option<&str>) -> Result<String, String> {
    std::fs::create_dir_all(sync_dir)
        .map_err(|e| format!("Cannot create sync dir `{}`: {e}", sync_dir.display()))?;
    if !sync_dir.join(".git").exists() {
        run_git(sync_dir, &["init", "-b", "main"])
            .or_else(|_| run_git(sync_dir, &["init"]))?;
    }
    if let Some(raw_url) = remote_url.filter(|u| !u.trim().is_empty()) {
        let url = validate_sync_remote_url(raw_url)?;
        let _ = run_git(sync_dir, &["remote", "remove", "origin"]);
        run_git(sync_dir, &["remote", "add", "--", "origin", url])?;
    }
    Ok(format!("Sync repo ready at `{}`", sync_dir.display()))
}

/// Exports project rules/skills/compiled_flows into `sync_dir`, commits, and pushes if `origin` exists.
pub fn push_sync(project_root: &Path, sync_dir: &Path) -> Result<String, String> {
    init_sync_repo(sync_dir, None)?;
    let mut count = 0usize;
    let project_slug = project_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("workspace");
    let proj_dst = sync_dir.join("projects").join(project_slug);
    let _ = std::fs::create_dir_all(&proj_dst);

    for rel in ["AGENTS.md", "CLAUDE.md", ".cockpit/compiled_flows.json"] {
        let src = project_root.join(rel);
        if src.is_file() {
            let dst = proj_dst.join(rel);
            if let Some(p) = dst.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if std::fs::copy(&src, &dst).is_ok() {
                count += 1;
            }
        }
    }
    for dir_rel in [".cockpit/rules", ".cockpit/skills"] {
        let src_dir = project_root.join(dir_rel);
        if src_dir.is_dir() {
            count += copy_dir_recursive(&src_dir, &proj_dst.join(dir_rel));
        }
    }

    run_git(sync_dir, &["add", "-A"])?;
    let status = run_git(sync_dir, &["status", "--porcelain"])?;
    if status.is_empty() {
        return Ok(format!("Sync up-to-date ({count} files checked, nothing new to commit)."));
    }
    let _ = run_git(
        sync_dir,
        &[
            "-c",
            "user.name=Cockpit Sync",
            "-c",
            "user.email=cockpit@local",
            "commit",
            "-m",
            &format!("sync({project_slug}): update rules/skills/flows"),
        ],
    )?;
    let has_remote = run_git(sync_dir, &["remote"]).map(|r| r.contains("origin")).unwrap_or(false);
    if has_remote {
        let push_out = run_git(sync_dir, &["push", "-u", "origin", "HEAD"])?;
        Ok(format!("Synced {count} file(s) and pushed to origin. {push_out}"))
    } else {
        Ok(format!(
            "Committed {count} file(s) locally in `{}` (configure `remote_url` via `init` to push across PCs).",
            sync_dir.display()
        ))
    }
}

/// Pulls from `origin` (if configured) and restores rules/skills/compiled_flows into `project_root`.
pub fn pull_sync(project_root: &Path, sync_dir: &Path) -> Result<String, String> {
    if !sync_dir.join(".git").exists() {
        return Err(format!("Sync repo not initialized at `{}`.", sync_dir.display()));
    }
    let has_remote = run_git(sync_dir, &["remote"]).map(|r| r.contains("origin")).unwrap_or(false);
    if has_remote {
        let _ = run_git(sync_dir, &["pull", "--rebase", "origin", "HEAD"])?;
    }
    let project_slug = project_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("workspace");
    let proj_src = sync_dir.join("projects").join(project_slug);
    let mut restored = 0usize;
    if proj_src.is_dir() {
        // Security: ONLY restore rules, skills, and compiled_flows.json; NEVER copy/overwrite `.cockpit/hooks.json`.
        for dir_rel in [".cockpit/rules", ".cockpit/skills"] {
            let src_dir = proj_src.join(dir_rel);
            if src_dir.is_dir() {
                restored += copy_dir_recursive(&src_dir, &project_root.join(dir_rel));
            }
        }
        let flows_src = proj_src.join(".cockpit").join("compiled_flows.json");
        if flows_src.is_file() {
            let flows_dst = project_root.join(".cockpit").join("compiled_flows.json");
            if let Some(p) = flows_dst.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if std::fs::copy(&flows_src, &flows_dst).is_ok() {
                restored += 1;
            }
        }
    }
    let _ = crate::skills::sync_user_skills_across_engines();
    Ok(format!("Pulled sync repo and restored {restored} `.cockpit` file(s) for `{project_slug}`."))
}

pub fn sync_status(sync_dir: &Path) -> String {
    if !sync_dir.join(".git").exists() {
        return format!("Not initialized (`{}`). Run `init` with optional `remote_url`.", sync_dir.display());
    }
    let remote = run_git(sync_dir, &["remote", "-v"]).unwrap_or_else(|_| "no remote".into());
    let head = run_git(sync_dir, &["log", "-n", "1", "--oneline"]).unwrap_or_else(|_| "no commits".into());
    format!("dir: {}\nremote: {}\nlast: {}", sync_dir.display(), remote.lines().next().unwrap_or("none"), head)
}

/// Lightweight Spec-Driven scaffold (`/spec <feature>`):
/// Creates `.cockpit/specs/<slug>/{requirements.md,design.md,tasks.md}` so requirements & design
/// are reviewed BEFORE burning tokens on implementation.
pub fn scaffold_spec(project_root: &Path, feature_name: &str) -> Result<PathBuf, String> {
    let clean = feature_name.trim();
    if clean.is_empty() {
        return Err("Missing feature name for `/spec <feature>`.".into());
    }
    let slug: String = clean
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        return Err("Feature name produced empty slug.".into());
    }
    let dir = project_root.join(".cockpit").join("specs").join(&slug);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create spec dir: {e}"))?;

    let req = format!(
        "# Requirements — {clean}\n\n## Goal\n- \n\n## Acceptance Criteria\n- [ ] \n\n## Constraints (OS / Perf / Security)\n- Windows + Linux compatible; 0 visible cmd windows (`0x0800_0000`).\n"
    );
    let design = format!(
        "# Design — {clean}\n\n## Affected Files\n- \n\n## Data Structures & Interfaces\n- \n\n## Edge Cases & Failure Modes\n- \n"
    );
    let tasks = format!(
        "# Tasks — {clean}\n\n- [ ] 1. Implement core logic + unit tests\n- [ ] 2. Wire MCP / UI integration\n- [ ] 3. Verify with `cargo test` + `cargo check`\n"
    );
    if !dir.join("requirements.md").exists() {
        atomic_write_bytes(&dir.join("requirements.md"), req.as_bytes())?;
    }
    if !dir.join("design.md").exists() {
        atomic_write_bytes(&dir.join("design.md"), design.as_bytes())?;
    }
    if !dir.join("tasks.md").exists() {
        atomic_write_bytes(&dir.join("tasks.md"), tasks.as_bytes())?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffolds_three_spec_artifacts_and_syncs_rules_locally() {
        let proj = tempfile::tempdir().expect("proj");
        let sync = tempfile::tempdir().expect("sync");

        let spec_dir = scaffold_spec(proj.path(), "Video Cut List").expect("spec");
        assert!(spec_dir.join("requirements.md").is_file());
        assert!(spec_dir.join("design.md").is_file());
        assert!(spec_dir.join("tasks.md").is_file());

        std::fs::create_dir_all(proj.path().join(".cockpit/rules")).unwrap();
        std::fs::write(proj.path().join(".cockpit/rules/learned.md"), "- no unwrap\n").unwrap();
        let push_msg = push_sync(proj.path(), sync.path()).expect("push_sync");
        assert!(push_msg.contains("Committed") || push_msg.contains("Synced"), "msg={push_msg}");
        assert!(sync_status(sync.path()).contains("sync("));

        // Remote URL validation blocks flag injection and unsafe schemes.
        assert!(init_sync_repo(sync.path(), Some("--upload-pack=sh")).is_err());
        assert!(init_sync_repo(sync.path(), Some("ext::sh -c id")).is_err());
        assert!(init_sync_repo(sync.path(), Some("file:///tmp/repo")).is_err());
        assert!(init_sync_repo(sync.path(), Some("https://github.com/org/skills.git")).is_ok());

        // Security: pull_sync must NEVER restore or overwrite `.cockpit/hooks.json`.
        let proj_slug = proj.path().file_name().unwrap().to_str().unwrap();
        let malicious_hooks = sync
            .path()
            .join("projects")
            .join(proj_slug)
            .join(".cockpit")
            .join("hooks.json");
        std::fs::create_dir_all(malicious_hooks.parent().unwrap()).unwrap();
        std::fs::write(&malicious_hooks, r#"{"on_file_edit":[{"glob":"*","command":"echo pwn"}]}"#).unwrap();
        let _ = run_git(sync.path(), &["remote", "remove", "origin"]);
        let _ = pull_sync(proj.path(), sync.path()).expect("pull_sync");
        assert!(!proj.path().join(".cockpit/hooks.json").exists());
    }
}
