//! Compact automatic Turn-1 `[Workspace Snapshot]` generator (<=1.5 KB, <=250 ms).
//!
//! Runs strictly on fresh (non-resumed) sessions in valid project directories so the model
//! starts oriented on git branch/status, 2-level layout, and entry scripts without spending
//! 2–4 discovery tool calls, while staying KV-cache safe (injected once in turn 1 only).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const DEFAULT_MAX_SNAPSHOT_BYTES: usize = 1500;
pub const DEFAULT_SNAPSHOT_TIMEOUT: Duration = Duration::from_millis(250);

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    ".next",
    "build",
    ".venv",
    "venv",
    "__pycache__",
    ".cache",
    ".turbo",
    ".idea",
    ".vscode",
    "coverage",
    "out",
];

/// Returns `true` when `dir` is a real project directory safe to snapshot
/// (never `$HOME`, filesystem roots, OS system directories, or Cockpit's loose general-chat dir).
pub fn is_valid_snapshot_project_dir(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let canon = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    // Reject filesystem roots (`/` or `C:\`).
    if canon.parent().is_none() {
        return false;
    }
    let normal_count = canon
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if normal_count == 0 {
        return false;
    }

    // Reject `$HOME` / `USERPROFILE` directly.
    for env_key in ["HOME", "USERPROFILE"] {
        if let Some(home) = std::env::var_os(env_key) {
            let home_path = Path::new(&home);
            let home_canon = fs::canonicalize(home_path).unwrap_or_else(|_| home_path.to_path_buf());
            if same_path_ci(&canon, &home_canon) {
                return false;
            }
        }
    }

    let norm = normalize_slashes(&canon).to_ascii_lowercase();
    // Reject OS/system directories and temp roots directly.
    let stripped = norm.strip_prefix("//?/").unwrap_or(&norm);
    if is_system_dir(stripped) {
        return false;
    }
    // Reject Cockpit's internal loose-chat workspace directories.
    if stripped.contains("/agent-orchestrator/general-chat")
        || stripped.contains("/agent-orchestrator-beta/general-chat")
    {
        return false;
    }

    true
}

fn normalize_slashes(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string()
}

fn same_path_ci(a: &Path, b: &Path) -> bool {
    let sa = normalize_slashes(a);
    let sb = normalize_slashes(b);
    let sa = sa.strip_prefix("//?/").unwrap_or(&sa);
    let sb = sb.strip_prefix("//?/").unwrap_or(&sb);
    if cfg!(target_os = "windows") {
        sa.eq_ignore_ascii_case(sb)
    } else {
        sa == sb
    }
}

fn is_system_dir(stripped_lower: &str) -> bool {
    if stripped_lower.is_empty() || stripped_lower == "/" {
        return true;
    }
    if stripped_lower.len() == 2 && stripped_lower.as_bytes()[1] == b':' {
        return true;
    }
    const SYSTEM_EXACT: &[&str] = &[
        "/etc",
        "/usr",
        "/bin",
        "/sbin",
        "/lib",
        "/lib64",
        "/var",
        "/proc",
        "/sys",
        "/dev",
        "/boot",
        "/root",
        "/tmp",
        "/system",
        "/library",
        "/applications",
        "/users",
        "/home",
        "c:/windows",
        "c:/windows/system32",
        "c:/program files",
        "c:/program files (x86)",
        "c:/programdata",
        "c:/users",
    ];
    SYSTEM_EXACT.contains(&stripped_lower)
}

/// Builds a compact `[Workspace Snapshot]` block bounded by `max_bytes` UTF-8 bytes
/// and a hard `timeout` circuit-breaker. Returns `None` on skip, error, or timeout (fail-open).
pub fn build_turn1_workspace_snapshot(
    working_dir: &Path,
    max_bytes: usize,
    timeout: Duration,
) -> Option<String> {
    if max_bytes < 120 || !is_valid_snapshot_project_dir(working_dir) {
        return None;
    }
    let deadline = Instant::now() + timeout;
    let mut sections: Vec<String> = Vec::with_capacity(3);

    if let Some(git_block) = collect_git_summary(working_dir, deadline) {
        sections.push(git_block);
    }
    if Instant::now() < deadline
        && let Some(scripts_block) = collect_entrypoints(working_dir)
    {
        sections.push(scripts_block);
    }
    if Instant::now() < deadline
        && let Some(tree_block) = collect_two_level_tree(working_dir, deadline)
    {
        sections.push(tree_block);
    }

    if sections.is_empty() {
        return None;
    }

    let mut out = String::from("[Workspace Snapshot]\n");
    out.push_str(&sections.join("\n"));
    Some(truncate_utf8_bytes(&out, max_bytes))
}

fn find_git_marker(dir: &Path) -> bool {
    let mut cur = Some(dir);
    for _ in 0..5 {
        let Some(p) = cur else {
            break;
        };
        if p.join(".git").exists() {
            return true;
        }
        cur = p.parent();
        if cur.is_some_and(|parent| parent.parent().is_none()) {
            break;
        }
    }
    false
}

fn collect_git_summary(working_dir: &Path, deadline: Instant) -> Option<String> {
    if !find_git_marker(working_dir) {
        return None;
    }
    if deadline.saturating_duration_since(Instant::now()) < Duration::from_millis(25) {
        return None;
    }

    let mut cmd = Command::new("git");
    cmd.args([
        "status",
        "--porcelain=v1",
        "-b",
        "--untracked-files=normal",
    ])
    .current_dir(working_dir)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd.spawn().ok()?;
    let stdout_pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::with_capacity(2048);
        let mut limited = stdout_pipe.take(8192);
        let _ = limited.read_to_end(&mut buf);
        buf
    });

    let exited_ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };

    if !exited_ok {
        return None;
    }

    let bytes = reader.join().ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    let branch_line = lines
        .next()
        .unwrap_or("")
        .trim_start_matches("## ")
        .trim()
        .to_string();
    let status_lines: Vec<&str> = lines
        .filter(|l| !l.trim().is_empty())
        .collect();

    let mut block = String::new();
    if !branch_line.is_empty() {
        block.push_str(&format!("git: {branch_line}"));
    } else {
        block.push_str("git: repo");
    }
    if status_lines.is_empty() {
        block.push_str(" (clean)");
    } else {
        let shown = status_lines.len().min(15);
        block.push_str(&format!(" ({} changed)", status_lines.len()));
        for line in status_lines.iter().take(shown) {
            block.push('\n');
            block.push_str("  ");
            block.push_str(line.trim_end());
        }
        if status_lines.len() > shown {
            block.push_str(&format!("\n  … (+{} more)", status_lines.len() - shown));
        }
    }
    Some(block)
}

fn load_root_gitignore_names(root: &Path) -> BTreeSet<String> {
    let mut ignored = BTreeSet::new();
    let Ok(raw) = fs::read_to_string(root.join(".gitignore")) else {
        return ignored;
    };
    for line in raw.lines().take(200) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        let cleaned = trimmed.trim_start_matches('/').trim_end_matches('/');
        if !cleaned.is_empty() && !cleaned.contains('*') && !cleaned.contains('/') {
            ignored.insert(cleaned.to_string());
        }
    }
    ignored
}

fn should_skip_entry(name: &str, gitignore: &BTreeSet<String>) -> bool {
    if SKIP_DIRS.contains(&name) || gitignore.contains(name) {
        return true;
    }
    name.starts_with('.')
        && !matches!(
            name,
            ".github" | ".cockpit" | ".env.example" | ".gitignore"
        )
}

fn collect_two_level_tree(working_dir: &Path, deadline: Instant) -> Option<String> {
    let gitignore = load_root_gitignore_names(working_dir);
    let entries = read_sorted_entries(working_dir, &gitignore)?;
    if entries.is_empty() {
        return None;
    }

    let mut lines = Vec::new();
    let max_top = 20usize;
    for (name, is_dir) in entries.iter().take(max_top) {
        if Instant::now() >= deadline {
            break;
        }
        if *is_dir {
            let child_path = working_dir.join(name);
            let sub = read_sorted_entries(&child_path, &gitignore).unwrap_or_default();
            if sub.is_empty() {
                lines.push(format!("{name}/"));
            } else {
                let preview: Vec<String> = sub
                    .iter()
                    .take(6)
                    .map(|(n, d)| if *d { format!("{n}/") } else { n.clone() })
                    .collect();
                let suffix = if sub.len() > 6 {
                    format!(", +{}", sub.len() - 6)
                } else {
                    String::new()
                };
                lines.push(format!("{name}/ [{}]", preview.join(", ") + &suffix));
            }
        } else {
            lines.push(name.clone());
        }
    }
    if entries.len() > max_top {
        lines.push(format!("… (+{} more)", entries.len() - max_top));
    }
    if lines.is_empty() {
        return None;
    }
    Some(format!("tree:\n  {}", lines.join("\n  ")))
}

fn read_sorted_entries(dir: &Path, gitignore: &BTreeSet<String>) -> Option<Vec<(String, bool)>> {
    let rd = fs::read_dir(dir).ok()?;
    let mut out = Vec::new();
    for entry in rd.flatten().take(200) {
        let name = entry.file_name().to_string_lossy().to_string();
        if should_skip_entry(&name, gitignore) {
            continue;
        }
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
        out.push((name, is_dir));
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Some(out)
}

fn collect_entrypoints(working_dir: &Path) -> Option<String> {
    let mut parts = Vec::new();

    if let Some(cargo) = summarize_cargo_toml(&working_dir.join("Cargo.toml")) {
        parts.push(cargo);
    }
    if let Some(pkg) = summarize_package_json(&working_dir.join("package.json")) {
        parts.push(pkg);
    }
    if let Some(mk) = summarize_makefile(&working_dir.join("Makefile")) {
        parts.push(mk);
    }
    if let Some(py) = summarize_pyproject(&working_dir.join("pyproject.toml")) {
        parts.push(py);
    }

    if parts.is_empty() {
        None
    } else {
        Some(format!("entrypoints: {}", parts.join(" | ")))
    }
}

fn summarize_cargo_toml(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let mut members = Vec::new();
    let mut bins = Vec::new();
    let mut pkg_name = None;
    let mut section = String::new();
    let mut in_members_arr = false;

    for line in raw.lines().take(220) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_members_arr = false;
            section = trimmed.to_string();
            continue;
        }
        if section == "[workspace]" {
            if trimmed.starts_with("members") {
                in_members_arr = !trimmed.contains(']');
                extract_quoted_items(trimmed, &mut members);
            } else if in_members_arr {
                extract_quoted_items(trimmed, &mut members);
                if trimmed.contains(']') {
                    in_members_arr = false;
                }
            }
        } else if section == "[package]"
            && pkg_name.is_none()
            && let Some(val) = parse_toml_string_field(trimmed, "name")
        {
            pkg_name = Some(val);
        } else if section == "[[bin]]"
            && let Some(val) = parse_toml_string_field(trimmed, "name")
        {
            bins.push(val);
        }
    }

    let mut pieces = Vec::new();
    if let Some(name) = pkg_name {
        pieces.push(format!("pkg={name}"));
    }
    if !members.is_empty() {
        let preview: Vec<&str> = members.iter().take(6).map(String::as_str).collect();
        pieces.push(format!("members=[{}]", preview.join(",")));
    }
    if !bins.is_empty() {
        let preview: Vec<&str> = bins.iter().take(4).map(String::as_str).collect();
        pieces.push(format!("bins=[{}]", preview.join(",")));
    }
    if pieces.is_empty() {
        Some("Cargo.toml".into())
    } else {
        Some(format!("Cargo({})", pieces.join(" ")))
    }
}

fn extract_quoted_items(line: &str, out: &mut Vec<String>) {
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let item = &rest[..end];
        if !item.is_empty() {
            out.push(item.to_string());
        }
        rest = &rest[end + 1..];
    }
}

fn parse_toml_string_field(line: &str, key: &str) -> Option<String> {
    let (lhs, rhs) = line.split_once('=')?;
    if lhs.trim() != key {
        return None;
    }
    let val = rhs.trim().trim_matches('"').trim_matches('\'');
    (!val.is_empty()).then(|| val.to_string())
}

fn summarize_package_json(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let scripts: Vec<String> = parsed
        .get("scripts")
        .and_then(|v| v.as_object())
        .map(|map| map.keys().take(10).cloned().collect())
        .unwrap_or_default();
    if scripts.is_empty() {
        let name = parsed.get("name").and_then(|v| v.as_str()).unwrap_or("node");
        Some(format!("package.json({name})"))
    } else {
        Some(format!("npm scripts=[{}]", scripts.join(",")))
    }
}

fn summarize_makefile(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let mut targets = Vec::new();
    for line in raw.lines().take(200) {
        if line.starts_with('\t') || line.starts_with(' ') || line.starts_with('#') {
            continue;
        }
        if let Some((lhs, _)) = line.split_once(':') {
            let target = lhs.trim();
            if !target.is_empty()
                && !target.starts_with('.')
                && !target.contains('$')
                && !target.contains('=')
                && !target.contains(' ')
            {
                targets.push(target.to_string());
                if targets.len() >= 8 {
                    break;
                }
            }
        }
    }
    if targets.is_empty() {
        Some("Makefile".into())
    } else {
        Some(format!("make=[{}]", targets.join(",")))
    }
}

fn summarize_pyproject(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let mut name = None;
    let mut scripts = Vec::new();
    let mut section = String::new();
    for line in raw.lines().take(200) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            continue;
        }
        if (section == "[project]" || section == "[tool.poetry]")
            && name.is_none()
            && let Some(v) = parse_toml_string_field(trimmed, "name")
        {
            name = Some(v);
        } else if (section == "[project.scripts]" || section == "[tool.poetry.scripts]")
            && let Some((lhs, _)) = trimmed.split_once('=')
        {
            let k = lhs.trim();
            if !k.is_empty() {
                scripts.push(k.to_string());
            }
        }
    }
    if !scripts.is_empty() {
        Some(format!(
            "pyproject(scripts=[{}])",
            scripts.iter().take(6).cloned().collect::<Vec<_>>().join(",")
        ))
    } else if let Some(n) = name {
        Some(format!("pyproject({n})"))
    } else {
        Some("pyproject.toml".into())
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let suffix = "\n…";
    let cap = max_bytes.saturating_sub(suffix.len());
    let mut end = cap.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = s[..end].trim_end().to_string();
    out.push_str(suffix);
    if out.len() > max_bytes {
        let mut hard = max_bytes;
        while hard > 0 && !out.is_char_boundary(hard) {
            hard -= 1;
        }
        out.truncate(hard);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project_dir(tag: &str) -> std::path::PathBuf {
        let unique = format!(
            "cockpit_snap_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn skips_nonexistent_home_and_root_dirs() {
        assert!(build_turn1_workspace_snapshot(
            Path::new("Z:/definitely/does/not/exist/cockpit-test"),
            DEFAULT_MAX_SNAPSHOT_BYTES,
            DEFAULT_SNAPSHOT_TIMEOUT,
        )
        .is_none());

        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            assert!(!is_valid_snapshot_project_dir(Path::new(&home)));
            assert!(build_turn1_workspace_snapshot(
                Path::new(&home),
                DEFAULT_MAX_SNAPSHOT_BYTES,
                DEFAULT_SNAPSHOT_TIMEOUT,
            )
            .is_none());
        }

        let root = if cfg!(target_os = "windows") {
            Path::new("C:\\")
        } else {
            Path::new("/")
        };
        assert!(!is_valid_snapshot_project_dir(root));
    }

    #[test]
    fn detects_cargo_and_package_json_respects_gitignore_and_caps_1500_bytes() {
        let dir = temp_project_dir("cargo_npm");
        fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/core\", \"crates/runtime\"]\n[[bin]]\nname = \"app\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("package.json"),
            r#"{"name":"demo","scripts":{"dev":"vite","test":"vitest","build":"tsc"}}"#,
        )
        .unwrap();
        fs::write(dir.join(".gitignore"), "ignored_secret/\n").unwrap();
        fs::create_dir_all(dir.join("crates/core")).unwrap();
        fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
        fs::create_dir_all(dir.join("target/debug")).unwrap();
        fs::create_dir_all(dir.join("ignored_secret")).unwrap();
        for i in 0..40 {
            fs::write(dir.join(format!("archivo_largo_ñ_{i:02}.rs")), "fn main() {}\n").unwrap();
        }

        let snap = build_turn1_workspace_snapshot(
            &dir,
            DEFAULT_MAX_SNAPSHOT_BYTES,
            Duration::from_secs(2),
        )
        .expect("valid project dir should produce snapshot");

        assert!(snap.starts_with("[Workspace Snapshot]"));
        assert!(snap.len() <= DEFAULT_MAX_SNAPSHOT_BYTES, "len={}", snap.len());
        assert!(snap.contains("Cargo("));
        assert!(snap.contains("crates/core"));
        assert!(snap.contains("npm scripts=["));
        assert!(!snap.contains("node_modules"));
        assert!(!snap.contains("target/"));
        assert!(!snap.contains("ignored_secret"));

        let _ = fs::remove_dir_all(&dir);
    }
}
