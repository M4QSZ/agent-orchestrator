//! Caché de deduplicación de lecturas, cálculo de deltas compactos y filtrado por consulta.

use super::*;

pub(super) fn record_mcp_file_touch(path: &str, modified: bool) {
    if let Ok(run_id) = std::env::var("COCKPIT_RUN_ID")
        && !run_id.trim().is_empty()
    {
        crate::coordination::record_file_touch(&run_id, &resolve_fs_path(Some(path)), modified);
    }
}

#[derive(Clone)]
pub(super) struct ReadCacheEntry {
    pub(super) mtime: u64,
    pub(super) len: u64,
    pub(super) slice: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct PersistedReadEntry {
    pub(super) thread_id: String,
    pub(super) scope: String,
    pub(super) canon: String,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) mtime: u64,
    pub(super) len: u64,
    pub(super) updated_ms: u64,
}

pub(super) type DedupKey = (String, String, String, usize, usize);

pub(super) fn read_dedup_cache() -> &'static std::sync::Mutex<std::collections::HashMap<DedupKey, ReadCacheEntry>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<DedupKey, ReadCacheEntry>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub(super) fn read_dedup_store_path() -> Option<std::path::PathBuf> {
    if let Ok(custom) = std::env::var("COCKPIT_READ_DEDUP_PATH")
        && !custom.trim().is_empty()
    {
        return Some(std::path::PathBuf::from(custom));
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(base.join("agent-orchestrator").join("read_dedup.json"))
}

pub(super) fn current_dedup_scope() -> (String, bool) {
    let is_subagent = std::env::var("COCKPIT_DELEGATE_DEPTH")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .is_some_and(|d| d > 0);
    if is_subagent {
        return (String::new(), false);
    }
    let scope = std::env::var("COCKPIT_DEDUP_SCOPE").unwrap_or_default();
    let trimmed = scope.trim().to_string();
    // Only persist across turns when bound to an active native session (not single-turn or empty).
    let persist = !trimmed.is_empty() && !trimmed.starts_with("turn:");
    (trimmed, persist)
}

pub(super) fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn load_persisted_dedup() -> Vec<PersistedReadEntry> {
    let Some(path) = read_dedup_store_path() else {
        return Vec::new();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<PersistedReadEntry>>(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn save_persisted_dedup(mut entries: Vec<PersistedReadEntry>) {
    let Some(path) = read_dedup_store_path() else {
        return;
    };
    if entries.len() > 256 {
        entries.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
        entries.truncate(256);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&entries) {
        let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub(super) fn lookup_persisted_dedup(
    thread_id: &str,
    scope: &str,
    canon: &str,
    start: usize,
    end: usize,
    mtime: u64,
    len: u64,
) -> bool {
    load_persisted_dedup().iter().any(|e| {
        e.thread_id == thread_id
            && e.scope == scope
            && e.canon == canon
            && e.start == start
            && e.end == end
            && e.mtime == mtime
            && e.len == len
    })
}

pub(super) fn record_persisted_dedup(
    thread_id: &str,
    scope: &str,
    canon: &str,
    start: usize,
    end: usize,
    mtime: u64,
    len: u64,
) {
    let mut entries = load_persisted_dedup();
    entries.retain(|e| {
        !(e.thread_id == thread_id
            && e.scope == scope
            && e.canon == canon
            && e.start == start
            && e.end == end)
    });
    entries.push(PersistedReadEntry {
        thread_id: thread_id.to_string(),
        scope: scope.to_string(),
        canon: canon.to_string(),
        start,
        end,
        mtime,
        len,
        updated_ms: now_epoch_ms(),
    });
    save_persisted_dedup(entries);
}

pub(super) fn invalidate_read_dedup_for(path: &str) {
    let canon = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string());
    if let Ok(mut map) = read_dedup_cache().lock() {
        map.retain(|(_, _, p, _, _), _| p != &canon);
    }
    let mut persisted = load_persisted_dedup();
    let before = persisted.len();
    persisted.retain(|e| e.canon != canon);
    if persisted.len() != before {
        save_persisted_dedup(persisted);
    }
}

pub(super) fn file_stamp(path: &str) -> (u64, u64) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    (mtime, meta.len())
}

/// Computes a compact line-level delta between two numbered slices (`123| code`).
/// Returns `Some(delta)` when the diff is smaller than 60% of `new_slice`.
pub(super) fn compact_slice_delta(prev_slice: &str, new_slice: &str) -> Option<String> {
    if prev_slice.is_empty() || new_slice.is_empty() || prev_slice == new_slice {
        return None;
    }
    let old_lines: Vec<&str> = prev_slice.lines().collect();
    let new_lines: Vec<&str> = new_slice.lines().collect();
    let max_len = old_lines.len().max(new_lines.len());
    let mut delta = Vec::new();
    for i in 0..max_len {
        let o = old_lines.get(i).copied();
        let n = new_lines.get(i).copied();
        if o != n {
            if let Some(ol) = o {
                delta.push(format!("- {ol}"));
            }
            if let Some(nl) = n {
                delta.push(format!("+ {nl}"));
            }
        }
    }
    if delta.is_empty() {
        return None;
    }
    let joined = delta.join("\n");
    if joined.len() * 100 < new_slice.len() * 60 {
        Some(joined)
    } else {
        None
    }
}

pub(super) fn filter_slice_with_focus(lines: &[&str], start: usize, end: usize, focus_query: &str) -> String {
    let tokens: Vec<String> = focus_query
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return lines[start - 1..end]
            .iter()
            .enumerate()
            .map(|(i, l)| format!("{}| {l}", start + i))
            .collect::<Vec<_>>()
            .join("\n");
    }
    let slice_len = end.saturating_sub(start - 1);
    let mut keep = vec![false; slice_len];
    let mut hits = 0usize;
    for (idx, line) in lines[start - 1..end].iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if tokens.iter().any(|t| lower.contains(t.as_str())) {
            hits += 1;
            let lo = idx.saturating_sub(3);
            let hi = (idx + 3).min(slice_len.saturating_sub(1));
            for slot in &mut keep[lo..=hi] {
                *slot = true;
            }
        }
    }
    if hits == 0 {
        return format!(
            "[focus_query `{focus_query}` sin coincidencias en L{start}-L{end}; quita focus_query o usa fs_search]"
        );
    }
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for (idx, line) in lines[start - 1..end].iter().enumerate() {
        if keep[idx] {
            if skipped > 0 {
                out.push(format!("... ({skipped} líneas omitidas) ..."));
                skipped = 0;
            }
            out.push(format!("{}| {line}", start + idx));
        } else {
            skipped += 1;
        }
    }
    if skipped > 0 {
        out.push(format!("... ({skipped} líneas omitidas) ..."));
    }
    out.join("\n")
}

