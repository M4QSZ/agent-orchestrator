//! Snapshots de archivos en worktree Git, diff resumido y recorte/volcado de prompts largos.

use std::path::{Path, PathBuf};
use std::process::Stdio;

#[cfg(target_os = "windows")]
use super::proxy::CREATE_NO_WINDOW;

pub(super) type FileFingerprint = (u64, Option<std::time::SystemTime>);

pub(super) fn snapshot_worktree(
    dir: &Path,
) -> std::collections::BTreeMap<String, Option<FileFingerprint>> {
    let mut map = std::collections::BTreeMap::new();
    if dir.as_os_str().is_empty() || !dir.is_dir() {
        return map;
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(["status", "--porcelain", "-uall"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(out) = cmd.output() else {
        return map;
    };
    if !out.status.success() {
        return map;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if line.len() < 4 || !line.is_char_boundary(3) {
            continue;
        }
        let raw = line[3..].trim();
        let target = raw.rsplit_once(" -> ").map_or(raw, |(_, rhs)| rhs);
        let rel = target.trim_matches('"').replace('\\', "/");
        if rel.is_empty() {
            continue;
        }
        let fp = std::fs::metadata(dir.join(&rel))
            .ok()
            .map(|m| (m.len(), m.modified().ok()));
        map.insert(rel, fp);
    }
    map
}

pub(super) fn changed_files_between(
    before: &std::collections::BTreeMap<String, Option<FileFingerprint>>,
    after: &std::collections::BTreeMap<String, Option<FileFingerprint>>,
) -> Vec<String> {
    after
        .iter()
        .filter(|(path, fp)| before.get(*path) != Some(*fp))
        .map(|(path, _)| path.clone())
        .collect()
}

pub(super) fn normalize_rel_path(working_dir: &Path, raw: &str) -> String {
    let clean_slashes = |s: &str| {
        let s = s.trim().replace('\\', "/");
        s.strip_prefix("//?/").unwrap_or(&s).to_string()
    };
    let candidate = clean_slashes(raw);
    if candidate.is_empty() {
        return String::new();
    }
    let mut prefixes = Vec::new();
    let raw_root = clean_slashes(&working_dir.to_string_lossy());
    if !raw_root.is_empty() {
        prefixes.push(raw_root);
    }
    if let Ok(canon) = std::fs::canonicalize(working_dir) {
        let c = clean_slashes(&canon.to_string_lossy());
        if !c.is_empty() && !prefixes.contains(&c) {
            prefixes.push(c);
        }
    }
    let mut rel = candidate.as_str();
    for prefix in &prefixes {
        let p_trim = prefix.trim_end_matches('/');
        if p_trim.is_empty() {
            continue;
        }
        let matched = if cfg!(windows) {
            rel.len() > p_trim.len()
                && rel
                    .get(..p_trim.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(p_trim))
                && rel.as_bytes().get(p_trim.len()) == Some(&b'/')
        } else {
            rel.len() > p_trim.len()
                && rel.starts_with(p_trim)
                && rel.as_bytes().get(p_trim.len()) == Some(&b'/')
        };
        if matched {
            rel = &rel[p_trim.len() + 1..];
            break;
        }
    }
    rel.trim_start_matches("./").to_string()
}

pub(super) fn git_diff_stat_for_files(dir: &Path, files: &[String]) -> Option<String> {
    if files.is_empty() || dir.as_os_str().is_empty() || !dir.is_dir() {
        return None;
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(["diff", "--stat", "--no-color", "--"])
        .args(files)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(25)
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub(super) fn extract_non_json_subagent_lines(lines: &[String]) -> Option<String> {
    let mut kept = Vec::new();
    let mut chars = 0usize;
    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('{') {
            continue;
        }
        let clipped: String = trimmed.chars().take(160).collect();
        chars += clipped.chars().count();
        kept.push(clipped);
        if kept.len() >= 8 || chars >= 400 {
            break;
        }
    }
    if kept.is_empty() {
        None
    } else {
        Some(kept.join("\n"))
    }
}

pub(super) fn clamp_prompt(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push_str("\n...[truncated for CLI length limit]");
    out
}

pub(super) fn spill_oversized_prompt(run_id: &str, content: &str) -> Option<(PathBuf, PathBuf)> {
    let dir = crate::skills::app_data_dir().join("tmp_prompts");
    std::fs::create_dir_all(&dir).ok()?;
    let safe_id: String = run_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    let file = dir.join(format!(
        "prompt_{}.txt",
        if safe_id.is_empty() { "turn" } else { &safe_id }
    ));
    crate::workspace_state::atomic_write_bytes(&file, content.as_bytes()).ok()?;
    Some((file, dir))
}
