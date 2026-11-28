//! Text Cartridge (#37*): KV-cache-safe compressed repository map.
//!
//! Builds a deterministic, static-prefix-friendly markdown cartridge cached at
//! `<root>/.cockpit/cartridge.md` keyed by an FNV-1a repo fingerprint.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use crate::code_intel::extract_skeleton;
use crate::telemetry::load_micro_skills_brief;
use crate::workspace_state::atomic_write_bytes;

const MIN_CARTRIDGE_BYTES: usize = 1_500;
const MAX_CARTRIDGE_BYTES: usize = 16_000;
const MAX_ENTRYPOINT_FILES: usize = 6;
const MAX_SKELETON_LINES_PER_FILE: usize = 40;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".cockpit",
    "target",
    "node_modules",
    "__pycache__",
    ".venv",
];

const PRIORITY_ENTRYPOINTS: &[&str] = &[
    "crates/runtime/src/lib.rs",
    "crates/core/src/lib.rs",
    "crates/ui/src/main.rs",
    "crates/ui/src/app.rs",
    "src/main.rs",
    "src/lib.rs",
    "main.py",
    "app.py",
    "src/index.ts",
    "index.ts",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartridgeInfo {
    pub path: PathBuf,
    pub fingerprint: String,
    pub content: String,
    pub cache_hit: bool,
    pub bytes: usize,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn is_ignored_dir_name(name: &str) -> bool {
    IGNORED_DIRS.iter().any(|&ignored| ignored == name)
}

fn run_git(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(args)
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
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Computes a deterministic 16-hex FNV-1a fingerprint for `root` using
/// `git rev-parse --short HEAD` + `git status --porcelain`, falling back to
/// sorted top-level directory entries when `root` is not a git repository.
pub fn compute_repo_fingerprint(root: &Path) -> String {
    if let Some(head) = run_git(root, &["rev-parse", "--short", "HEAD"]) {
        let status = run_git(root, &["status", "--porcelain"]).unwrap_or_default();
        let material = format!("{}\n{}", head.trim(), status);
        return format!("{:016x}", fnv1a_64(material.as_bytes()));
    }

    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_dir_name(&name) {
                continue;
            }
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
            let len = meta.as_ref().map_or(0, |m| m.len());
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            entries.push(format!("{name}|{}|{len}|{mtime}", if is_dir { "d" } else { "f" }));
        }
    }
    entries.sort();
    let material = entries.join("\n");
    format!("{:016x}", fnv1a_64(material.as_bytes()))
}

fn build_top_level_tree(root: &Path) -> String {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_dir_name(&name) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                let mut children = Vec::new();
                if let Ok(sub_rd) = std::fs::read_dir(&path) {
                    for sub in sub_rd.flatten() {
                        let sub_name = sub.file_name().to_string_lossy().into_owned();
                        if is_ignored_dir_name(&sub_name) {
                            continue;
                        }
                        if sub.path().is_dir() {
                            children.push(format!("{sub_name}/"));
                        } else {
                            children.push(sub_name);
                        }
                    }
                }
                children.sort();
                let preview = if children.is_empty() {
                    String::new()
                } else if children.len() <= 6 {
                    format!(" ({})", children.join(", "))
                } else {
                    format!(
                        " ({}, +{} more)",
                        children[..6].join(", "),
                        children.len() - 6
                    )
                };
                dirs.push(format!("- {name}/{preview}"));
            } else {
                files.push(format!("- {name}"));
            }
        }
    }
    dirs.sort();
    files.sort();
    let mut lines = Vec::with_capacity(dirs.len() + files.len());
    lines.extend(dirs);
    lines.extend(files);
    if lines.is_empty() {
        "(empty workspace)".to_string()
    } else {
        lines.join("\n")
    }
}

fn is_candidate_source_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "rs" | "py" | "luau" | "lua" | "ts" | "tsx"
    )
}

fn collect_source_candidates(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<(u64, String, PathBuf)>,
) {
    if depth > 3 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_dir_name(&name) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_source_candidates(root, &path, depth + 1, out);
        } else if path.is_file() && is_candidate_source_file(&path) {
            let size = entry.metadata().map_or(0, |m| m.len());
            if size == 0 {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((size, rel, path));
        }
    }
}

fn select_entrypoint_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut selected = Vec::new();
    let mut seen = HashSet::new();

    for &rel in PRIORITY_ENTRYPOINTS {
        if selected.len() >= MAX_ENTRYPOINT_FILES {
            break;
        }
        let full = root.join(rel);
        if full.is_file() && seen.insert(rel.to_string()) {
            selected.push((rel.to_string(), full));
        }
    }

    if selected.len() < MAX_ENTRYPOINT_FILES {
        let mut candidates = Vec::new();
        collect_source_candidates(root, root, 0, &mut candidates);
        candidates.sort_by(|a, b| Reverse(a.0).cmp(&Reverse(b.0)).then_with(|| a.1.cmp(&b.1)));
        for (_, rel, full) in candidates {
            if selected.len() >= MAX_ENTRYPOINT_FILES {
                break;
            }
            if seen.insert(rel.clone()) {
                selected.push((rel, full));
            }
        }
    }

    selected
}

fn truncate_to_max_bytes(mut text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    const SUFFIX: &str = "\n<!-- truncated -->\n";
    let budget = max_bytes.saturating_sub(SUFFIX.len());
    let mut end = budget.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    if let Some(last_nl) = text.rfind('\n')
        && last_nl > end / 2
    {
        text.truncate(last_nl);
    }
    text.push_str(SUFFIX);
    if text.len() > max_bytes {
        let mut hard = max_bytes;
        while hard > 0 && !text.is_char_boundary(hard) {
            hard -= 1;
        }
        text.truncate(hard);
    }
    text
}

/// Loads the cached cartridge from `<root>/.cockpit/cartridge.md` if its fingerprint
/// header matches, or rebuilds and atomically writes a fresh compressed cartridge.
pub fn build_or_load_cartridge(root: &Path, max_bytes: usize) -> Result<CartridgeInfo, String> {
    let clamped_max = max_bytes.clamp(MIN_CARTRIDGE_BYTES, MAX_CARTRIDGE_BYTES);
    let fingerprint = compute_repo_fingerprint(root);
    let header = format!("<!-- cartridge:{fingerprint} -->");
    let path = root.join(".cockpit").join("cartridge.md");

    if let Ok(existing) = std::fs::read_to_string(&path)
        && existing.lines().next().map(str::trim) == Some(header.as_str())
    {
        let bytes = existing.len();
        return Ok(CartridgeInfo {
            path,
            fingerprint,
            content: existing,
            cache_hit: true,
            bytes,
        });
    }

    let mut sections = Vec::new();
    sections.push(header);
    sections.push(format!("## Tree\n{}", build_top_level_tree(root)));

    if let Some(brief) = load_micro_skills_brief(root) {
        sections.push(format!("## Micro-Skills\n{brief}"));
    }

    let entrypoints = select_entrypoint_files(root);
    if !entrypoints.is_empty() {
        let mut skel_blocks = Vec::new();
        for (rel, full) in entrypoints {
            let Ok(source) = std::fs::read_to_string(&full) else {
                continue;
            };
            let skel = extract_skeleton(&full, &source, false, Some(MAX_SKELETON_LINES_PER_FILE));
            let trimmed = skel.trim();
            if !trimmed.is_empty() {
                skel_blocks.push(format!("### `{rel}`\n```text\n{trimmed}\n```"));
            }
        }
        if !skel_blocks.is_empty() {
            sections.push(format!("## Key Entrypoints\n{}", skel_blocks.join("\n\n")));
        }
    }

    let mut content = sections.join("\n\n");
    content.push('\n');
    let content = truncate_to_max_bytes(content, clamped_max);
    let bytes = content.len();

    atomic_write_bytes(&path, content.as_bytes())?;

    Ok(CartridgeInfo {
        path,
        fingerprint,
        content,
        cache_hit: false,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_stable_and_changes_on_repo_mutation() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("README.md"), "# Demo\n").expect("write readme");

        let fp1 = compute_repo_fingerprint(dir.path());
        let fp2 = compute_repo_fingerprint(dir.path());
        assert_eq!(fp1.len(), 16);
        assert_eq!(fp1, fp2);

        std::fs::write(dir.path().join("extra.txt"), "changed").expect("write extra");
        let fp3 = compute_repo_fingerprint(dir.path());
        assert_ne!(fp1, fp3);
    }

    #[test]
    fn build_and_cache_hit_on_second_call() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src")).expect("mkdir src");
        std::fs::write(
            dir.path().join("src/lib.rs"),
            "pub fn hello(name: &str) -> String {\n    format!(\"hi {name}\")\n}\n",
        )
        .expect("write lib.rs");

        let first = build_or_load_cartridge(dir.path(), 4000).expect("first build");
        assert!(!first.cache_hit);
        assert!(first.path.is_file());
        assert!(
            first
                .content
                .starts_with(&format!("<!-- cartridge:{} -->", first.fingerprint))
        );
        assert!(first.content.contains("src/lib.rs"));
        assert_eq!(first.bytes, first.content.len());

        let second = build_or_load_cartridge(dir.path(), 4000).expect("second load");
        assert!(second.cache_hit);
        assert_eq!(second.fingerprint, first.fingerprint);
        assert_eq!(second.content, first.content);
        assert_eq!(second.bytes, first.bytes);
    }

    #[test]
    fn respects_max_bytes_cap() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src")).expect("mkdir src");
        for idx in 0..6 {
            let mut body = String::new();
            for fn_i in 0..80 {
                body.push_str(&format!(
                    "pub fn generated_function_{idx}_{fn_i}(alpha: usize, beta: usize) -> usize {{ alpha + beta }}\n"
                ));
            }
            std::fs::write(dir.path().join(format!("src/mod_{idx}.rs")), body)
                .expect("write large rs");
        }

        let info = build_or_load_cartridge(dir.path(), 2000).expect("build capped");
        assert!(!info.cache_hit);
        assert!(
            info.bytes <= 2000,
            "expected cartridge <= 2000 bytes, got {}",
            info.bytes
        );
        assert_eq!(info.bytes, info.content.len());
        assert!(
            info.content
                .starts_with(&format!("<!-- cartridge:{} -->", info.fingerprint))
        );
    }
}
