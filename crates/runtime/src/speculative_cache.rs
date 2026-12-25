//! PASTE (#33): Speculative Out-of-Order Pre-Execution Cache for idempotent read-only tools.
//!
//! While the LLM is reasoning or reading a file, Cockpit can warm `fs_skeleton` and `git diff`
//! results in the background keyed by `(kind, path, mtime_ns)`. Subsequent MCP calls hit memory
//! in ~0 ms and automatically invalidate whenever the file's mtime changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};

const MAX_CACHE_ENTRIES: usize = 128;
const MAX_GIT_DIFF_ENTRIES: usize = 32;
const MAX_CACHED_VALUE_BYTES: usize = 128 * 1024;
const MAX_IN_FLIGHT_PREFETCHES: usize = 3;
const GIT_DIFF_TTL_SECS: u64 = 5;

fn cap_cached_string(mut s: String) -> String {
    if s.len() <= MAX_CACHED_VALUE_BYTES {
        return s;
    }
    let mut end = MAX_CACHED_VALUE_BYTES;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s
}

fn insert_git_diff_bounded(
    map: &mut HashMap<String, GitDiffEntry>,
    key: String,
    output: String,
) {
    let now = Instant::now();
    map.retain(|_, v| now.duration_since(v.inserted_at).as_secs() <= GIT_DIFF_TTL_SECS);
    while map.len() >= MAX_GIT_DIFF_ENTRIES && !map.contains_key(&key) {
        let Some(oldest_key) = map
            .iter()
            .min_by_key(|(_, v)| v.inserted_at)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        map.remove(&oldest_key);
    }
    map.insert(
        key,
        GitDiffEntry {
            output: cap_cached_string(output),
            inserted_at: now,
        },
    );
}

#[derive(Debug, Clone)]
struct SkeletonEntry {
    mtime_ns: u128,
    max_lines: Option<usize>,
    output: String,
    inserted_at: Instant,
}

#[derive(Debug, Clone)]
struct GitDiffEntry {
    output: String,
    inserted_at: Instant,
}

#[derive(Default)]
struct SpeculativeStore {
    skeletons: HashMap<(String, bool), SkeletonEntry>,
    git_diffs: HashMap<String, GitDiffEntry>,
    hits: u64,
    misses: u64,
}

static STORE: OnceLock<Mutex<SpeculativeStore>> = OnceLock::new();
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

fn store() -> &'static Mutex<SpeculativeStore> {
    STORE.get_or_init(|| Mutex::new(SpeculativeStore::default()))
}

fn file_mtime_ns(path: &Path) -> Option<u128> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    modified.duration_since(UNIX_EPOCH).ok().map(|d| d.as_nanos())
}

fn canonical_key(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy().replace('\\', "/");
    let stripped = raw
        .strip_prefix("//?/")
        .or_else(|| raw.strip_prefix("//./"))
        .unwrap_or(&raw);
    if cfg!(windows) {
        stripped.to_ascii_lowercase()
    } else {
        stripped.to_string()
    }
}

fn slice_skeleton_lines(output: &str, max_lines: usize) -> String {
    let mut lines = output.lines();
    let mut kept: Vec<&str> = Vec::with_capacity(max_lines);
    for _ in 0..max_lines {
        if let Some(l) = lines.next() {
            kept.push(l);
        } else {
            break;
        }
    }
    kept.join("\n")
}

/// Returns a mtime-validated cached skeleton if available, or `None` on miss/stale.
/// A cached unbounded (`max_lines: None`) skeleton satisfies any `max_lines: Some(n)` query at 0ms.
pub fn get_skeleton(
    path: &Path,
    include_docstrings: bool,
    max_lines: Option<usize>,
) -> Option<String> {
    let mtime_ns = file_mtime_ns(path)?;
    let key = (canonical_key(path), include_docstrings);
    let mut guard = store().lock().ok()?;
    if let Some(entry) = guard.skeletons.get(&key)
        && entry.mtime_ns == mtime_ns
    {
        if entry.max_lines == max_lines {
            let out = entry.output.clone();
            guard.hits = guard.hits.saturating_add(1);
            return Some(out);
        }
        if let Some(req_max) = max_lines
            && entry.max_lines.is_none_or(|cached_max| req_max <= cached_max)
        {
            let out = slice_skeleton_lines(&entry.output, req_max);
            guard.hits = guard.hits.saturating_add(1);
            return Some(out);
        }
    }
    guard.misses = guard.misses.saturating_add(1);
    None
}

/// Inserts a freshly computed skeleton into the speculative cache.
pub fn put_skeleton(
    path: &Path,
    include_docstrings: bool,
    max_lines: Option<usize>,
    output: String,
) {
    let Some(mtime_ns) = file_mtime_ns(path) else {
        return;
    };
    let key = (canonical_key(path), include_docstrings);
    if let Ok(mut guard) = store().lock() {
        // Never downgrade a cached full skeleton (`max_lines: None`) with a narrower slice.
        if let Some(existing) = guard.skeletons.get(&key)
            && existing.mtime_ns == mtime_ns
            && existing.max_lines.is_none()
            && max_lines.is_some()
        {
            return;
        }
        if guard.skeletons.len() >= MAX_CACHE_ENTRIES && !guard.skeletons.contains_key(&key) {
            if let Some(oldest_key) = guard
                .skeletons
                .iter()
                .min_by_key(|(_, v)| v.inserted_at)
                .map(|(k, _)| k.clone())
            {
                guard.skeletons.remove(&oldest_key);
            }
        }
        guard.skeletons.insert(
            key,
            SkeletonEntry {
                mtime_ns,
                max_lines,
                output: cap_cached_string(output),
                inserted_at: Instant::now(),
            },
        );
    }
}

/// Invalidates cached entries for `path` (e.g., right after `fs_patch`).
pub fn invalidate_path(path: &Path) {
    let key = canonical_key(path);
    if let Ok(mut guard) = store().lock() {
        guard.skeletons.remove(&(key.clone(), false));
        guard.skeletons.remove(&(key, true));
        guard.git_diffs.clear();
    }
}

struct InFlightGuard;
impl Drop for InFlightGuard {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Spawns a bounded background thread to warm the skeleton cache for `paths` while the LLM thinks.
pub fn prefetch_skeletons(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let prev = IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    if prev >= MAX_IN_FLIGHT_PREFETCHES {
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
        return;
    }
    let spawn_res = std::thread::Builder::new()
        .name("cockpit-spec-prefetch".into())
        .spawn(move || {
            let _guard = InFlightGuard;
            for path in paths.into_iter().take(6) {
                if !path.is_file() || crate::hooks::is_sensitive_path(&path) {
                    continue;
                }
                if get_skeleton(&path, false, None).is_some() {
                    continue;
                }
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if text.len() > 600_000 {
                        continue;
                    }
                    let skel = crate::code_intel::extract_skeleton(&path, &text, false, None);
                    put_skeleton(&path, false, None, skel);
                }
            }
        });
    if spawn_res.is_err() {
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Returns a short-TTL cached `git diff --stat` / diff summary for `root`, or computes it.
pub fn get_or_compute_git_diff(root: &Path) -> Option<String> {
    let key = canonical_key(root);
    if let Ok(mut guard) = store().lock()
        && let Some(entry) = guard.git_diffs.get(&key)
        && entry.inserted_at.elapsed().as_secs() <= GIT_DIFF_TTL_SECS
    {
        let out = entry.output.clone();
        guard.hits = guard.hits.saturating_add(1);
        return Some(out);
    }

    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["diff", "--stat"])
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
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if let Ok(mut guard) = store().lock() {
        guard.misses = guard.misses.saturating_add(1);
        insert_git_diff_bounded(&mut guard.git_diffs, key, text.clone());
    }
    Some(text)
}

/// Returns `(hits, misses, cached_skeletons)` for telemetry/status diagnostics.
pub fn stats() -> (u64, u64, usize) {
    store()
        .lock()
        .map(|g| (g.hits, g.misses, g.skeletons.len()))
        .unwrap_or((0, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_cache_hits_and_invalidates_on_edit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("demo.rs");
        std::fs::write(&file, "pub fn alpha() -> i32 { 1 }\n").expect("write");

        assert!(get_skeleton(&file, false, None).is_none());
        put_skeleton(&file, false, None, "1: pub fn alpha() -> i32\n2: pub fn beta() -> i32\n3: pub fn gamma() -> i32".into());
        assert_eq!(
            get_skeleton(&file, false, None).as_deref(),
            Some("1: pub fn alpha() -> i32\n2: pub fn beta() -> i32\n3: pub fn gamma() -> i32")
        );
        // Prefetched full skeleton satisfies narrowed `max_lines` query at 0ms.
        assert_eq!(
            get_skeleton(&file, false, Some(2)).as_deref(),
            Some("1: pub fn alpha() -> i32\n2: pub fn beta() -> i32")
        );

        invalidate_path(&file);
        assert!(get_skeleton(&file, false, None).is_none());
    }

    #[test]
    fn git_diff_cache_and_value_sizes_remain_bounded() {
        let mut diffs = HashMap::new();
        for i in 0..(MAX_GIT_DIFF_ENTRIES + 20) {
            insert_git_diff_bounded(&mut diffs, format!("repo-{i}"), format!("diff {i}"));
        }
        assert!(diffs.len() <= MAX_GIT_DIFF_ENTRIES);

        let huge = "a".repeat(MAX_CACHED_VALUE_BYTES + 4096);
        let capped = cap_cached_string(huge);
        assert!(capped.len() <= MAX_CACHED_VALUE_BYTES);
    }
}
