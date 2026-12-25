//! Diff Risk Heatmap (Meta RADAR-lite, 0 LLM tokens).
//!
//! Scores every hunk in a unified `git diff` from 0..=100 based on security/concurrency/runtime
//! hazards, deleted assertions/tests, and historical bug-fix churn in `git log`, sorting the
//! highest-risk hunks first so reviewers inspect the dangerous lines immediately.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HunkRisk {
    pub file: String,
    pub header: String,
    pub score: u8,
    pub level: String,
    pub added_lines: usize,
    pub removed_lines: usize,
    pub reasons: Vec<String>,
}

fn hidden_git(root: &Path, args: &[&str]) -> Option<String> {
    // Bypass `cli_shims/` directly so internal diff analysis never breaks if a shim is stale
    // and never wastes a shim hop on machine-parsed `git diff` / `git log`.
    let shim_dir = crate::cli_filter::cli_shims_dir();
    let raw_path = std::env::var_os("PATH");
    let clean_path = crate::cli_filter::cleaned_path_excluding_dir(raw_path.as_deref(), &shim_dir);
    let git_bin = crate::cli_filter::resolve_real_program_excluding_dir(
        "git",
        raw_path.as_deref(),
        &shim_dir,
    )
    .unwrap_or_else(|| std::path::PathBuf::from("git"));
    let mut cmd = Command::new(git_bin);
    cmd.current_dir(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("COCKPIT_FILTER_ACTIVE", "1")
        .env("PATH", &clean_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn historical_fix_churn(root: &Path) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    let Some(raw) = hidden_git(
        root,
        &[
            "log",
            "-n",
            "80",
            "--grep=fix",
            "-i",
            "--name-only",
            "--pretty=format:",
        ],
    ) else {
        return counts;
    };
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        *counts.entry(line.replace('\\', "/")).or_insert(0) += 1;
    }
    counts
}

/// Scores all hunks inside a unified diff string, optionally boosted by git fix-churn history.
pub fn score_unified_diff(diff: &str, fix_churn: &HashMap<String, usize>) -> Vec<HunkRisk> {
    let mut results = Vec::new();
    let mut current_file = String::new();
    let mut current_header = String::new();
    let mut current_body = Vec::<String>::new();

    let flush = |file: &str,
                 header: &str,
                 body: &[String],
                 out: &mut Vec<HunkRisk>| {
        if file.is_empty() || header.is_empty() {
            return;
        }
        let mut score = 0u16;
        let mut reasons = Vec::<String>::new();
        let mut added = 0usize;
        let mut removed = 0usize;
        let mut deleted_asserts = 0usize;

        let file_low = file.to_ascii_lowercase();
        if file_low.contains("auth")
            || file_low.contains("remote_server")
            || file_low.contains("hooks")
            || file_low.contains("security")
            || file_low.contains("vpn")
        {
            score += 25;
            reasons.push("security-sensitive file".into());
        }
        if let Some(&fixes) = fix_churn.get(file)
            && fixes >= 3
        {
            score += 18;
            reasons.push(format!("high bug-fix churn ({fixes} recent fixes)"));
        }

        let hazard_rules: &[(&str, u16, &str)] = &[
            ("unsafe ", 35, "unsafe block"),
            ("unsafe{", 35, "unsafe block"),
            ("command::new(", 22, "external process spawn"),
            ("mutex", 15, "locking/concurrency"),
            ("rwlock", 15, "locking/concurrency"),
            ("atomic", 12, "atomic concurrency"),
            (".unwrap()", 12, "panicking unwrap()"),
            ("std::fs::remove", 22, "filesystem deletion"),
            ("token", 14, "auth/token handling"),
            ("password", 20, "credential handling"),
            ("sql", 16, "SQL/DB query"),
            ("sendinput", 20, "OS input injection"),
        ];

        for line in body {
            if let Some(code) = line.strip_prefix('+') {
                added += 1;
                let low = code.to_ascii_lowercase();
                for &(needle, pts, why) in hazard_rules {
                    if low.contains(needle) && !reasons.iter().any(|r| r == why) {
                        score += pts;
                        reasons.push(why.to_string());
                    }
                }
            } else if let Some(code) = line.strip_prefix('-') {
                removed += 1;
                let low = code.to_ascii_lowercase();
                if low.contains("assert!") || low.contains("assert_eq!") || low.contains("assert_ne!") {
                    deleted_asserts += 1;
                }
            }
        }
        if deleted_asserts > 0 {
            score += 25;
            reasons.push(format!("deleted {deleted_asserts} test assertion(s)"));
        }
        if added + removed >= 80 {
            score += 12;
            reasons.push("large hunk (>=80 changed lines)".into());
        }

        let final_score = score.min(100) as u8;
        let level = match final_score {
            70..=100 => "critical",
            45..=69 => "high",
            20..=44 => "medium",
            _ => "low",
        };
        out.push(HunkRisk {
            file: file.to_string(),
            header: header.to_string(),
            score: final_score,
            level: level.to_string(),
            added_lines: added,
            removed_lines: removed,
            reasons,
        });
    };

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            flush(&current_file, &current_header, &current_body, &mut results);
            current_file = rest.trim().to_string();
            current_header.clear();
            current_body.clear();
        } else if line.starts_with("@@ ") {
            flush(&current_file, &current_header, &current_body, &mut results);
            current_header = line.chars().take(64).collect();
            current_body.clear();
        } else if !current_header.is_empty() && (line.starts_with('+') || line.starts_with('-')) {
            current_body.push(line.to_string());
        }
    }
    flush(&current_file, &current_header, &current_body, &mut results);

    results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.file.cmp(&b.file)));
    results
}

/// Runs `git diff` on `root` and returns a risk-sorted heatmap of all hunks.
pub fn analyze_repo_diff(root: &Path) -> Result<Vec<HunkRisk>, String> {
    let diff = hidden_git(root, &["diff", "-U1"])
        .ok_or_else(|| "git diff failed (not a git repo or git unavailable).".to_string())?;
    if diff.trim().is_empty() {
        return Ok(Vec::new());
    }
    let churn = historical_fix_churn(root);
    Ok(score_unified_diff(&diff, &churn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_unsafe_and_security_hunks_above_cosmetic_edits() {
        let diff = "\
diff --git a/README.md b/README.md
--- a/README.md
+++ b/README.md
@@ -1,2 +1,2 @@
-old title
+new title
diff --git a/crates/runtime/src/remote_server.rs b/crates/runtime/src/remote_server.rs
--- a/crates/runtime/src/remote_server.rs
+++ b/crates/runtime/src/remote_server.rs
@@ -40,4 +40,6 @@ fn handle_auth() {
-assert_eq!(token, expected);
+unsafe { raw_ptr.write(token); }
+let cmd = Command::new(\"sh\");
";
        let mut churn = HashMap::new();
        churn.insert("crates/runtime/src/remote_server.rs".into(), 4);
        let hunks = score_unified_diff(diff, &churn);
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[0].file, "crates/runtime/src/remote_server.rs");
        assert!(hunks[0].score >= 70, "score={}", hunks[0].score);
        assert_eq!(hunks[0].level, "critical");
        assert_eq!(hunks[1].level, "low");
    }
}
