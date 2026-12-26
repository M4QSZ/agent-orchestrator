//! Utilidades de texto, títulos, directorios por defecto, autocompletado y formato de bugs.

use super::*;

/// Strips legacy/internal remote source markers such as `[Android · 2aba2b83-...]` or
/// `[Cockpit remoto · <uuid>]` from a prompt or title so chats always display clean conventional text.
pub(in crate::app) fn strip_remote_source_prefix(text: &str) -> (Option<&'static str>, &str) {
    let trimmed = text.trim_start();
    let Some(rest) = trimmed.strip_prefix('[') else {
        return (None, text);
    };
    let Some(close_ix) = rest.find(']') else {
        return (None, text);
    };
    let tag = rest[..close_ix].trim();
    let lower = tag.to_ascii_lowercase();
    let source = if lower == "android"
        || lower.starts_with("android ")
        || lower.starts_with("android·")
        || lower == "ios"
        || lower.starts_with("ios ")
        || lower == "iphone"
        || lower.starts_with("iphone ")
        || lower == "móvil"
        || lower.starts_with("móvil ")
        || lower == "movil"
        || lower.starts_with("movil ")
        || lower == "mobile"
        || lower.starts_with("mobile ")
    {
        Some("Móvil")
    } else if lower == "cockpit remoto" || lower.starts_with("cockpit remoto ") || lower.starts_with("cockpit remoto·") {
        Some("Cockpit remoto")
    } else {
        None
    };
    let Some(src) = source else {
        return (None, text);
    };
    let after = rest[close_ix + 1..].trim_start_matches(['\r', '\n', ' ', '\t']);
    (Some(src), after)
}

pub(in crate::app) fn make_chat_title(prompt: &str) -> String {
    let (_, clean_prompt) = strip_remote_source_prefix(prompt);
    let first = clean_prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .trim();
    let mut s: String = first.chars().take(48).collect();
    if first.chars().count() > 48 {
        s.push('…');
    }
    if s.is_empty() {
        "Nuevo chat".into()
    } else {
        s
    }
}

/// Repairs legacy chat titles that were previously saved as `[Android · <uuid>]` by deriving
/// a clean title from the first clean user message or falling back to a conventional label.
pub(in crate::app) fn clean_remote_thread_title(raw_title: &str, turns: &[ChatTurn]) -> String {
    let (src, stripped) = strip_remote_source_prefix(raw_title);
    if src.is_none() {
        return raw_title.to_owned();
    }
    if !stripped.trim().is_empty() {
        return make_chat_title(stripped);
    }
    for turn in turns {
        if turn.is_user {
            let candidate = make_chat_title(&turn.user_text);
            if candidate != "Nuevo chat" {
                return candidate;
            }
        }
    }
    if src == Some("Cockpit remoto") {
        "Chat remoto".into()
    } else {
        "Chat móvil".into()
    }
}

pub(in crate::app) fn saved_effort(value: Option<&str>) -> Option<&'static str> {
    ["low", "medium", "high", "xhigh", "max", "ultra"]
        .into_iter()
        .find(|&effort| value == Some(effort))
}

pub(in crate::app) fn unavailable_model(kind: AgentKind, id: &str, label: &str) -> ActiveModel {
    ActiveModel {
        kind,
        id: id.to_owned(),
        label: if label.is_empty() { kind.display_name().into() } else { label.to_owned() },
        hint: "Fuera del catálogo actual".into(),
        efforts: Vec::new(),
        is_custom: false,
        is_discovered: false,
        is_free_hint: false,
        context_window: None,
    }
}

pub(in crate::app) fn user_message_preview(text: &str) -> Option<&str> {
    let mut lines = 1;
    for (count, (index, ch)) in text.char_indices().enumerate() {
        if count == 900 || (ch == '\n' && lines == 12) {
            return Some(text[..index].trim_end());
        }
        if ch == '\n' {
            lines += 1;
        }
    }
    None
}

pub(in crate::app) fn clip_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((index, _)) => format!("{}…", &s[..index]),
        None => s.to_owned(),
    }
}

/// Inserts zero-width spaces (`\u{200B}`) inside unbroken tokens (long URLs, paths, error paths)
/// so GPUI's whitespace-only line wrapper can break them inside chat bubbles instead of overflowing.
pub(in crate::app) fn soft_wrap_long_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut run = 0usize;
    for ch in text.chars() {
        out.push(ch);
        if ch.is_whitespace() {
            run = 0;
        } else {
            run += 1;
            if matches!(ch, '.' | '/' | '\\' | '_' | '-' | ':' | ']' | ')' | ',') && run >= 14 {
                out.push('\u{200B}');
                run = 0;
            } else if run >= 32 {
                out.push('\u{200B}');
                run = 0;
            }
        }
    }
    out
}

pub(in crate::app) fn usable_working_dir(path: &Path) -> bool {
    if !path.is_dir() { return false; }
    let normalized = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    if cfg!(windows) {
        if normalized.split('/').any(|component| component == "windowsapps")
            || normalized.contains("/windows/system32")
            || normalized.contains("/windows/syswow64")
        { return false; }
    } else {
        let trimmed = normalized.trim_end_matches('/');
        if trimmed.is_empty()
            || matches!(
                trimmed,
                "/applications" | "/system" | "/library" | "/usr" | "/bin" | "/sbin" | "/etc" | "/var" | "/private"
            )
            || normalized.contains(".app/contents")
        {
            return false;
        }
    }
    true
}

pub(in crate::app) fn default_working_dir() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() && usable_working_dir(&cwd) {
        return cwd;
    }
    if let Some(repo) = bridges::detect_cockpit_repo_root().filter(|dir| usable_working_dir(dir)) {
        return repo;
    }
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from).filter(|dir| usable_working_dir(dir)).unwrap_or_else(|| PathBuf::from("."))
}

pub(in crate::app) fn general_chat_dir() -> PathBuf {
    let dir = skills::app_data_dir().join("general-chats");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub(in crate::app) fn is_general_chat_dir(path: &Path) -> bool {
    let base = skills::app_data_dir().join("general-chats");
    if path == base || (path.parent() == Some(base.as_path()) && path.file_name()
        .and_then(|n| n.to_str()).is_some_and(|s|s.starts_with("space-"))) {
        return true;
    }
    let name_ok = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("general-chats"));
    let parent_ok = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().starts_with("agent-orchestrator"));
    name_ok && parent_ok
}

const WORKSPACE_SCAN_SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".next",
    "dist",
    "build",
    "__pycache__",
    ".venv",
    ".cockpit",
    ".idea",
    ".vscode",
    ".turbo",
    ".cache",
    "out",
    "coverage",
    "vendor",
    "Pods",
    "DerivedData",
    ".gradle",
    ".dart_tool",
    "tmp",
];

fn detect_nested_repos_with_depth(root_canon: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut repos = Vec::new();
    let mut queue = VecDeque::new();
    queue.push_back((root_canon.to_path_buf(), 0usize));

    while let Some((dir, depth)) = queue.pop_front() {
        if depth >= max_depth {
            continue;
        }
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut subdirs: Vec<PathBuf> = read_dir
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !path.is_dir() {
                    return None;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if WORKSPACE_SCAN_SKIP_DIRS.contains(&name.as_str()) {
                    return None;
                }
                Some(path)
            })
            .collect();
        subdirs.sort_by(|a, b| {
            a.to_string_lossy()
                .to_ascii_lowercase()
                .cmp(&b.to_string_lossy().to_ascii_lowercase())
        });

        for sub in subdirs {
            if sub.join(".git").exists() {
                repos.push(sub.clone());
            }
            if depth + 1 < max_depth {
                queue.push_back((sub, depth + 1));
            }
        }
    }
    repos
}

/// Detects nested Git repositories under `root` up to depth 3, skipping common build/cache directories.
pub(in crate::app) fn detect_nested_repos(root: &Path) -> Vec<PathBuf> {
    let Ok(root_canon) = std::fs::canonicalize(root) else {
        return Vec::new();
    };
    if root_canon.parent().is_none() {
        return Vec::new();
    }
    detect_nested_repos_with_depth(&root_canon, 3)
}

fn scan_git_workspace_entries(root_canon: &Path, max_entries: usize) -> Option<Vec<WorkspaceEntry>> {
    use std::collections::HashSet;
    use std::process::{Command, Stdio};

    let mut cmd = Command::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd
        .args([
            "-c",
            "core.quotepath=false",
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root_canon)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut seen_files: HashSet<String> = HashSet::new();

    for line in stdout.lines() {
        let rel = line.replace('\\', "/");
        let rel = rel.trim().trim_start_matches("./").trim_end_matches('/');
        if rel.is_empty() {
            continue;
        }
        let segments: Vec<&str> = rel.split('/').collect();
        if segments
            .iter()
            .take(segments.len().saturating_sub(1))
            .any(|seg| WORKSPACE_SCAN_SKIP_DIRS.contains(seg))
        {
            continue;
        }
        if segments.len() == 1 && WORKSPACE_SCAN_SKIP_DIRS.contains(&segments[0]) {
            continue;
        }
        // Synthesize parent directories.
        let mut parent = String::new();
        for seg in segments.iter().take(segments.len().saturating_sub(1)) {
            if !parent.is_empty() {
                parent.push('/');
            }
            parent.push_str(seg);
            seen_dirs.insert(parent.clone());
        }
        seen_files.insert(rel.to_string());
        if seen_files.len() + seen_dirs.len() >= max_entries.saturating_sub(1) {
            break;
        }
    }

    if seen_files.is_empty() {
        return None;
    }

    // Include nested git repos found at depth 1..=2 (e.g. `Agenda-Equipo/inertia`).
    for repo in detect_nested_repos_with_depth(root_canon, 2) {
        if let Ok(rel) = repo.strip_prefix(root_canon) {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if !rel_str.is_empty() {
                let segments: Vec<&str> = rel_str.split('/').collect();
                let mut parent = String::new();
                for seg in segments {
                    if !parent.is_empty() {
                        parent.push('/');
                    }
                    parent.push_str(seg);
                    seen_dirs.insert(parent.clone());
                }
            }
        }
    }

    let mut entries: Vec<WorkspaceEntry> = Vec::with_capacity(
        (seen_dirs.len() + seen_files.len() + 1).min(max_entries),
    );
    let mut dirs: Vec<String> = seen_dirs.into_iter().collect();
    dirs.sort_by_key(|a| a.to_ascii_lowercase());
    let mut files: Vec<String> = seen_files.into_iter().collect();
    files.sort_by_key(|a| a.to_ascii_lowercase());

    entries.push(WorkspaceEntry {
        rel_path: "./".to_string(),
        is_dir: true,
    });
    for rel_path in dirs {
        if entries.len() >= max_entries {
            break;
        }
        entries.push(WorkspaceEntry {
            rel_path,
            is_dir: true,
        });
    }
    for rel_path in files {
        if entries.len() >= max_entries {
            break;
        }
        entries.push(WorkspaceEntry {
            rel_path,
            is_dir: false,
        });
    }
    Some(entries)
}

pub(in crate::app) fn scan_workspace_entries(root: &Path) -> Vec<WorkspaceEntry> {
    let mut result = vec![WorkspaceEntry {
        rel_path: "./".to_string(),
        is_dir: true,
    }];
    let Ok(root_canon) = std::fs::canonicalize(root) else {
        return result;
    };
    if root_canon.parent().is_none() {
        return result;
    }

    pub(in crate::app) const MAX_ENTRIES: usize = 4000;
    pub(in crate::app) const MAX_DEPTH: usize = 8;
    let is_home_dir = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .and_then(|h| std::fs::canonicalize(h).ok())
        .is_some_and(|h| h == root_canon);
    // Avoid descending into macOS TCC-protected folders (`~/Desktop`, `~/Documents`,
    // `~/Downloads`, `~/Library`, `~/Pictures`) when launched with `$HOME` as default dir.
    let max_depth = if is_home_dir { 1 } else { MAX_DEPTH };

    if !is_home_dir && root_canon.join(".git").exists() {
        if let Some(git_entries) = scan_git_workspace_entries(&root_canon, MAX_ENTRIES) {
            return git_entries;
        }
    }

    let mut queue = VecDeque::new();
    queue.push_back((root_canon.clone(), 0usize));

    while let Some((dir, depth)) = queue.pop_front() {
        if result.len() >= MAX_ENTRIES || depth >= max_depth {
            continue;
        }
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };

        let mut children: Vec<(String, PathBuf, bool)> = read_dir
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = path.is_dir();
                if is_dir && WORKSPACE_SCAN_SKIP_DIRS.contains(&name.as_str()) {
                    return None;
                }
                let rel = path.strip_prefix(&root_canon).ok()?;
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if rel_str.is_empty() {
                    return None;
                }
                Some((rel_str, path, is_dir))
            })
            .collect();

        children.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()))
        });

        for (rel_path, path, is_dir) in children {
            result.push(WorkspaceEntry { rel_path, is_dir });
            if result.len() >= MAX_ENTRIES {
                break;
            }
            if is_dir {
                queue.push_back((path, depth + 1));
            }
        }
    }

    result
}

pub(in crate::app) fn extract_trigger_at_cursor(
    text: &str,
    cursor: usize,
    symbol: char,
) -> Option<(usize, usize, String)> {
    let mut end = cursor.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let token_start = before
        .rfind(char::is_whitespace)
        .and_then(|idx| {
            before[idx..]
                .chars()
                .next()
                .map(|ch| idx + ch.len_utf8())
        })
        .unwrap_or(0);
    let token = &before[token_start..end];
    let query = token.strip_prefix(symbol)?;
    // Ignore filesystem paths like `/usr/bin/python` when looking for `/` slash commands.
    if symbol == '/' && query.contains('/') {
        return None;
    }
    Some((token_start, end, query.to_string()))
}

pub(in crate::app) fn is_usage_failure(msg: &str) -> bool {
    matches!(classify_failure(msg), FailureKind::Quota | FailureKind::Credits | FailureKind::Context)
}

pub(in crate::app) fn collect_turn_ansi_tail(ansi_lines: &[Vec<StyledSegment>], max_lines: usize) -> Vec<String> {
    let mut out = Vec::new();
    for row in ansi_lines.iter().rev() {
        let joined: String = row.iter().map(|s| s.text.as_str()).collect();
        let clean = joined.trim();
        if !clean.is_empty() {
            out.push(clean.to_string());
            if out.len() >= max_lines {
                break;
            }
        }
    }
    out.reverse();
    out
}

pub(in crate::app) fn format_bug_report_clipboard(entries: &[&BugReportEntry]) -> String {
    let diags: Vec<orchestrator_runtime::diagnostics::Entry> =
        entries.iter().map(|e| e.diag.clone()).collect();
    orchestrator_runtime::diagnostics::format_compact_report(&diags)
}

pub(in crate::app) fn is_blocked_delegation_text(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("requires approval") || line.contains("approval policy is never")
}

pub(in crate::app) fn is_stderr_blocked_delegation_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with('{') {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("approval policy is never")
        || lower.contains("rejected by approval policy")
        || lower.contains("blocked by approval policy")
        || (lower.contains("requires approval") && lower.contains("approval policy"))
}

#[cfg(test)]
mod remote_prefix_tests {
    use super::*;

    #[test]
    fn strip_remote_prefix_removes_android_uuid_and_preserves_body() {
        let raw = "[Android · 2aba2b83-4bec-4ad0-a9d5-26b02dcd9d00]\nHola, revisa el build";
        let (src, body) = strip_remote_source_prefix(raw);
        assert_eq!(src, Some("Móvil"));
        assert_eq!(body, "Hola, revisa el build");
        assert_eq!(make_chat_title(raw), "Hola, revisa el build");
    }

    #[test]
    fn strip_remote_prefix_handles_cockpit_remoto_and_normal_brackets() {
        let (src, body) = strip_remote_source_prefix("[Cockpit remoto · 1234]\nRun tests");
        assert_eq!(src, Some("Cockpit remoto"));
        assert_eq!(body, "Run tests");

        let (src2, body2) = strip_remote_source_prefix("[FIX] preserve ordinary brackets");
        assert_eq!(src2, None);
        assert_eq!(body2, "[FIX] preserve ordinary brackets");
    }

    #[test]
    fn scan_workspace_entries_includes_depth5_files_and_detects_nested_repos() {
        let base = std::env::temp_dir().join(format!(
            "cockpit_ws_scan_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let deep_file = base.join("crates/ui/src/app/composer.rs");
        let skipped_file = base.join(".cockpit/internal.json");
        let nested_repo = base.join("Agenda-Equipo/inertia");
        std::fs::create_dir_all(deep_file.parent().unwrap()).unwrap();
        std::fs::write(&deep_file, "// composer\n").unwrap();
        std::fs::create_dir_all(skipped_file.parent().unwrap()).unwrap();
        std::fs::write(&skipped_file, "{}\n").unwrap();
        std::fs::create_dir_all(nested_repo.join(".git")).unwrap();

        let entries = scan_workspace_entries(&base);
        assert!(
            entries
                .iter()
                .any(|e| e.rel_path == "crates/ui/src/app/composer.rs" && !e.is_dir),
            "depth-5 file must be included in scan_workspace_entries"
        );
        assert!(
            entries
                .iter()
                .any(|e| e.rel_path == "Agenda-Equipo/inertia" && e.is_dir),
            "nested repo dir must be included"
        );
        assert!(
            !entries
                .iter()
                .any(|e| e.rel_path.starts_with(".cockpit") || e.rel_path.contains("/.git")),
            "SKIP_DIRS and .git internals must be excluded"
        );

        let repos = detect_nested_repos(&base);
        let expected = std::fs::canonicalize(&nested_repo).unwrap();
        assert_eq!(repos, vec![expected]);

        let _ = std::fs::remove_dir_all(&base);
    }
}
