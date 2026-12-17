//! Caché de deduplicación de lecturas, cálculo de deltas compactos y filtrado por consulta.

use super::*;

pub(super) fn record_mcp_file_touch(path: &str, modified: bool) {
    if let Ok(run_id) = std::env::var("COCKPIT_RUN_ID")
        && !run_id.trim().is_empty()
    {
        crate::coordination::record_file_touch(&run_id, &resolve_fs_path(Some(path)), modified);
    }
}

pub(super) const READ_DEDUP_MAX_ENTRIES: usize = 128;
pub(super) const READ_DEDUP_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct ReadCacheEntry {
    pub(super) mtime: u64,
    pub(super) len: u64,
    pub(super) slice: String,
    pub(super) seq: u64,
}

pub(super) fn next_read_cache_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn insert_read_dedup_entry(
    map: &mut std::collections::HashMap<DedupKey, ReadCacheEntry>,
    key: DedupKey,
    mtime: u64,
    len: u64,
    slice: String,
) {
    let stored_slice = if slice.len() <= READ_DEDUP_MAX_BYTES {
        slice
    } else {
        String::new()
    };
    let seq = next_read_cache_seq();
    map.insert(
        key.clone(),
        ReadCacheEntry {
            mtime,
            len,
            slice: stored_slice,
            seq,
        },
    );
    let mut total_bytes: usize = map.values().map(|e| e.slice.len()).sum();
    while map.len() > READ_DEDUP_MAX_ENTRIES || total_bytes > READ_DEDUP_MAX_BYTES {
        let oldest = map
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, entry)| entry.seq)
            .map(|(k, _)| k.clone());
        let Some(old_key) = oldest else {
            break;
        };
        if let Some(removed) = map.remove(&old_key) {
            total_bytes = total_bytes.saturating_sub(removed.slice.len());
        }
    }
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
) -> Option<(usize, usize)> {
    load_persisted_dedup().into_iter().find_map(|e| {
        if e.thread_id == thread_id
            && e.scope == scope
            && e.canon == canon
            && e.start <= start
            && end <= e.end
            && e.mtime == mtime
            && e.len == len
        {
            Some((e.start, e.end))
        } else {
            None
        }
    })
}

/// Busca una lectura en memoria sin cambios que cubra exactamente o contenga `[start..=end]`.
pub(super) fn find_covering_cached_range(
    map: &mut std::collections::HashMap<DedupKey, ReadCacheEntry>,
    thread_id: &str,
    scope: &str,
    canon: &str,
    start: usize,
    end: usize,
    mtime: u64,
    len: u64,
) -> Option<(usize, usize, usize)> {
    let found_key = map
        .iter()
        .find_map(|(k, e)| {
            if k.0 == thread_id
                && k.1 == scope
                && k.2 == canon
                && k.3 <= start
                && end <= k.4
                && e.mtime == mtime
                && e.len == len
            {
                Some((k.clone(), e.slice.len()))
            } else {
                None
            }
        });
    if let Some((key, slice_len)) = found_key {
        if let Some(entry) = map.get_mut(&key) {
            entry.seq = next_read_cache_seq();
        }
        return Some((key.3, key.4, slice_len));
    }
    None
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
    let matches_canon = |entry_canon: &str| {
        entry_canon == canon
            || entry_canon
                .strip_prefix(&canon)
                .is_some_and(|rest| rest.starts_with('#'))
    };
    if let Ok(mut map) = read_dedup_cache().lock() {
        map.retain(|(_, _, p, _, _), _| !matches_canon(p));
    }
    let mut persisted = load_persisted_dedup();
    let before = persisted.len();
    persisted.retain(|e| !matches_canon(&e.canon));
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

fn strip_line_prefix(line: &str) -> &str {
    line.split_once("| ").map_or(line, |(_, body)| body)
}

/// Computes a compact line-level delta between two numbered slices (`123| code`) using
/// common prefix/suffix alignment so inserting/removing lines never shifts the whole file.
/// Returns `Some(delta)` when the diff is smaller than 60% of `new_slice`.
pub(super) fn compact_slice_delta(prev_slice: &str, new_slice: &str) -> Option<String> {
    if prev_slice.is_empty() || new_slice.is_empty() || prev_slice == new_slice {
        return None;
    }
    let old_lines: Vec<&str> = prev_slice.lines().collect();
    let new_lines: Vec<&str> = new_slice.lines().collect();

    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && strip_line_prefix(old_lines[prefix]) == strip_line_prefix(new_lines[prefix])
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix + prefix < old_lines.len()
        && suffix + prefix < new_lines.len()
        && strip_line_prefix(old_lines[old_lines.len() - 1 - suffix])
            == strip_line_prefix(new_lines[new_lines.len() - 1 - suffix])
    {
        suffix += 1;
    }

    let old_mid_end = old_lines.len() - suffix;
    let new_mid_end = new_lines.len() - suffix;
    if prefix == old_mid_end && prefix == new_mid_end {
        return None;
    }

    let mut delta = Vec::new();
    let ctx_before = prefix.saturating_sub(2);
    for l in &new_lines[ctx_before..prefix] {
        delta.push(format!("  {l}"));
    }
    for ol in &old_lines[prefix..old_mid_end] {
        delta.push(format!("- {ol}"));
    }
    for nl in &new_lines[prefix..new_mid_end] {
        delta.push(format!("+ {nl}"));
    }
    let ctx_after_end = (new_mid_end + 2).min(new_lines.len());
    for l in &new_lines[new_mid_end..ctx_after_end] {
        delta.push(format!("  {l}"));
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

#[cfg(test)]
mod dedup_upgrade_tests {
    use super::*;

    #[test]
    fn compact_slice_delta_aligns_after_line_insertion() {
        let mut old_lines = Vec::new();
        let mut new_lines = Vec::new();
        for i in 1..=30 {
            old_lines.push(format!("{i}| let value_{i} = compute_step({i});"));
        }
        new_lines.push("1| let value_1 = compute_step(1);".to_string());
        new_lines.push("2| // newly inserted line".to_string());
        for i in 2..=30 {
            new_lines.push(format!("{}| let value_{i} = compute_step({i});", i + 1));
        }
        let delta = compact_slice_delta(&old_lines.join("\n"), &new_lines.join("\n"))
            .expect("prefix/suffix alignment should produce a compact delta");
        assert!(delta.contains("+ 2| // newly inserted line"));
        assert!(!delta.contains("value_25"));
    }

    #[test]
    fn find_covering_cached_range_matches_contained_slices() {
        let mut map = std::collections::HashMap::new();
        let key = ("t1".into(), "s1".into(), "/repo/a.rs".into(), 10, 120);
        insert_read_dedup_entry(&mut map, key, 1000, 4096, "10| fn demo() {}".into());
        assert_eq!(
            find_covering_cached_range(&mut map, "t1", "s1", "/repo/a.rs", 25, 60, 1000, 4096),
            Some((10, 120, 16))
        );
        // Modified file (different mtime) must NEVER dedup.
        assert_eq!(
            find_covering_cached_range(&mut map, "t1", "s1", "/repo/a.rs", 25, 60, 1001, 4096),
            None
        );
        // Out-of-range slice must NOT dedup.
        assert_eq!(
            find_covering_cached_range(&mut map, "t1", "s1", "/repo/a.rs", 25, 130, 1000, 4096),
            None
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_dedup_cache_bounds_entries_and_bytes_evicting_oldest() {
        let mut map = std::collections::HashMap::new();
        for i in 0..(READ_DEDUP_MAX_ENTRIES + 32) {
            let key: DedupKey = ("t1".into(), "s1".into(), format!("file_{i}.rs"), 1, 10);
            insert_read_dedup_entry(&mut map, key, i as u64, 100, format!("line {i}"));
        }
        assert_eq!(map.len(), READ_DEDUP_MAX_ENTRIES);
        assert!(
            !map.contains_key(&("t1".into(), "s1".into(), "file_0.rs".into(), 1, 10)),
            "oldest entry must be evicted once entry cap is exceeded"
        );
        let newest_idx = READ_DEDUP_MAX_ENTRIES + 31;
        assert!(
            map.contains_key(&(
                "t1".into(),
                "s1".into(),
                format!("file_{newest_idx}.rs"),
                1,
                10
            )),
            "newest entry must remain cached"
        );

        // Now verify the 4 MiB byte cap evicts oldest slices cleanly.
        let mut byte_map = std::collections::HashMap::new();
        let chunk = "x".repeat(512 * 1024); // 512 KiB each; 10 entries = 5 MiB > 4 MiB cap
        for i in 0..10 {
            let key: DedupKey = ("t2".into(), "s2".into(), format!("big_{i}.rs"), 1, 500);
            insert_read_dedup_entry(&mut byte_map, key, i as u64, chunk.len() as u64, chunk.clone());
        }
        let total_bytes: usize = byte_map.values().map(|e| e.slice.len()).sum();
        assert!(
            total_bytes <= READ_DEDUP_MAX_BYTES,
            "cached slice bytes {total_bytes} exceeded {READ_DEDUP_MAX_BYTES}"
        );
        assert!(
            !byte_map.contains_key(&("t2".into(), "s2".into(), "big_0.rs".into(), 1, 500)),
            "oldest big slice must be evicted under byte cap"
        );
        assert!(
            byte_map.contains_key(&("t2".into(), "s2".into(), "big_9.rs".into(), 1, 500)),
            "newest big slice must remain cached"
        );
    }
}

