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

pub(super) fn resolve_dedup_scope(
    is_subagent: bool,
    raw_scope: Option<&str>,
    thread_id: Option<&str>,
    thread_epoch: Option<&str>,
) -> (String, bool) {
    if is_subagent {
        return (String::new(), false);
    }
    if let Some(trimmed) = raw_scope.map(str::trim).filter(|s| !s.is_empty()) {
        // Thread-epoch scopes (e.g. `ClaudeCode:thread:<tid>:e0`) and native session scopes
        // persist cleanly across T1->T2; explicit `turn:<id>` scopes stay single-turn.
        let persist = !trimmed.starts_with("turn:");
        return (trimmed.to_string(), persist);
    }
    if let Some(tid) = thread_id.map(str::trim).filter(|s| !s.is_empty()) {
        let ep = thread_epoch
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("0");
        return (format!("thread:{tid}:e{ep}"), true);
    }
    (String::new(), false)
}

pub(super) fn current_dedup_scope() -> (String, bool) {
    let is_subagent = std::env::var("COCKPIT_DELEGATE_DEPTH")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .is_some_and(|d| d > 0);
    let raw_scope = std::env::var("COCKPIT_DEDUP_SCOPE").ok();
    let thread_id = std::env::var("COCKPIT_THREAD_ID").ok();
    let thread_epoch = std::env::var("COCKPIT_THREAD_EPOCH")
        .or_else(|_| std::env::var("COCKPIT_SESSION_EPOCH"))
        .ok();
    resolve_dedup_scope(
        is_subagent,
        raw_scope.as_deref(),
        thread_id.as_deref(),
        thread_epoch.as_deref(),
    )
}

const PERSISTED_DEDUP_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(1_500);

#[derive(Default)]
pub(super) struct PersistedDedupStore {
    path: Option<std::path::PathBuf>,
    disk_stamp: Option<(u64, u64)>,
    entries: Vec<PersistedReadEntry>,
    dirty: bool,
    last_flush: Option<std::time::Instant>,
    disk_reads: usize,
    disk_writes: usize,
}

fn persisted_disk_stamp(path: &std::path::Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((mtime, meta.len()))
}

fn read_persisted_entries_from(path: &std::path::Path) -> Vec<PersistedReadEntry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<PersistedReadEntry>>(&raw).ok())
        .unwrap_or_default()
}

fn write_persisted_entries_to(path: &std::path::Path, entries: &mut Vec<PersistedReadEntry>) {
    if entries.len() > 256 {
        entries.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
        entries.truncate(256);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(entries) {
        let _ = crate::workspace_state::atomic_write_bytes(path, json.as_bytes());
    }
}

fn merge_persisted_entries(
    in_mem: &mut Vec<PersistedReadEntry>,
    disk_entries: Vec<PersistedReadEntry>,
) {
    for disk in disk_entries {
        if let Some(existing) = in_mem.iter_mut().find(|e| {
            e.thread_id == disk.thread_id
                && e.scope == disk.scope
                && e.canon == disk.canon
                && e.start == disk.start
                && e.end == disk.end
        }) {
            if disk.updated_ms > existing.updated_ms {
                *existing = disk;
            }
        } else {
            in_mem.push(disk);
        }
    }
    if in_mem.len() > 256 {
        in_mem.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
        in_mem.truncate(256);
    }
}

impl PersistedDedupStore {
    fn sync_from_disk(&mut self, path: &std::path::Path) {
        if self.path.as_deref() != Some(path) {
            self.flush_now();
            self.path = Some(path.to_path_buf());
            self.entries = read_persisted_entries_from(path);
            self.disk_reads += 1;
            self.disk_stamp = persisted_disk_stamp(path);
            self.dirty = false;
            self.last_flush = None;
            return;
        }
        let cur_stamp = persisted_disk_stamp(path);
        if cur_stamp == self.disk_stamp {
            return;
        }
        let disk_entries = read_persisted_entries_from(path);
        self.disk_reads += 1;
        if !self.dirty {
            self.entries = disk_entries;
        } else {
            merge_persisted_entries(&mut self.entries, disk_entries);
        }
        self.disk_stamp = cur_stamp;
    }

    fn flush_now(&mut self) -> bool {
        if !self.dirty {
            return false;
        }
        let Some(path) = self.path.clone() else {
            self.dirty = false;
            return false;
        };
        write_persisted_entries_to(&path, &mut self.entries);
        self.disk_writes += 1;
        self.disk_stamp = persisted_disk_stamp(&path);
        self.dirty = false;
        self.last_flush = Some(std::time::Instant::now());
        true
    }

    fn lookup(
        &mut self,
        path: &std::path::Path,
        thread_id: &str,
        scope: &str,
        canon: &str,
        start: usize,
        end: usize,
        mtime: u64,
        len: u64,
    ) -> Option<(usize, usize)> {
        self.sync_from_disk(path);
        self.entries.iter().find_map(|e| {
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

    /// Records an entry in RAM and flushes immediately if the debounce window elapsed.
    /// Returns `true` if flushed immediately, `false` if deferred (dirty in RAM).
    fn record(
        &mut self,
        path: &std::path::Path,
        entry: PersistedReadEntry,
        debounce: std::time::Duration,
    ) -> bool {
        self.sync_from_disk(path);
        if let Some(existing) = self.entries.iter_mut().find(|e| {
            e.thread_id == entry.thread_id
                && e.scope == entry.scope
                && e.canon == entry.canon
                && e.start == entry.start
                && e.end == entry.end
        }) {
            if existing.mtime == entry.mtime
                && existing.len == entry.len
                && entry.updated_ms.saturating_sub(existing.updated_ms) < 10_000
            {
                return false;
            }
            *existing = entry;
        } else {
            self.entries.push(entry);
            if self.entries.len() > 256 {
                self.entries.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
                self.entries.truncate(256);
            }
        }
        self.dirty = true;
        if self.last_flush.is_none_or(|t| t.elapsed() >= debounce) {
            self.flush_now();
            return true;
        }
        false
    }

    fn invalidate(&mut self, path: &std::path::Path, matches_canon: impl Fn(&str) -> bool) -> bool {
        self.sync_from_disk(path);
        let before = self.entries.len();
        self.entries.retain(|e| !matches_canon(&e.canon));
        if self.entries.len() != before {
            self.dirty = true;
            self.flush_now();
            true
        } else {
            false
        }
    }
}

fn persisted_dedup_store() -> &'static std::sync::Mutex<PersistedDedupStore> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<PersistedDedupStore>> =
        std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new(PersistedDedupStore::default()))
}

fn persisted_dedup_flusher_signal() -> &'static (std::sync::Mutex<bool>, std::sync::Condvar) {
    static SIGNAL: std::sync::OnceLock<(std::sync::Mutex<bool>, std::sync::Condvar)> =
        std::sync::OnceLock::new();
    SIGNAL.get_or_init(|| (std::sync::Mutex::new(false), std::sync::Condvar::new()))
}

fn notify_persisted_dedup_flusher() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("cockpit-read-dedup-flusher".into())
            .spawn(|| {
                let (lock, cvar) = persisted_dedup_flusher_signal();
                loop {
                    let wait_for = {
                        let store = persisted_dedup_store()
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        if !store.dirty {
                            None
                        } else {
                            let elapsed = store
                                .last_flush
                                .map(|t| t.elapsed())
                                .unwrap_or(PERSISTED_DEDUP_DEBOUNCE);
                            Some(PERSISTED_DEDUP_DEBOUNCE.saturating_sub(elapsed))
                        }
                    };
                    match wait_for {
                        None => {
                            let Ok(mut pending) = lock.lock() else {
                                return;
                            };
                            while !*pending {
                                pending = match cvar.wait(pending) {
                                    Ok(g) => g,
                                    Err(_) => return,
                                };
                            }
                            *pending = false;
                        }
                        Some(delay) if !delay.is_zero() => {
                            let Ok(mut pending) = lock.lock() else {
                                return;
                            };
                            *pending = false;
                            let _ = cvar.wait_timeout(pending, delay);
                        }
                        Some(_) => {
                            let mut store = persisted_dedup_store()
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            store.flush_now();
                        }
                    }
                }
            });
    });
    let (lock, cvar) = persisted_dedup_flusher_signal();
    if let Ok(mut pending) = lock.lock() {
        *pending = true;
        cvar.notify_one();
    }
}

pub(super) fn flush_persisted_dedup_now() {
    let mut store = persisted_dedup_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    store.flush_now();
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
    let mut store = persisted_dedup_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    store.sync_from_disk(&path);
    store.entries.clone()
}

pub(super) fn save_persisted_dedup(entries: Vec<PersistedReadEntry>) {
    let Some(path) = read_dedup_store_path() else {
        return;
    };
    let mut store = persisted_dedup_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    store.path = Some(path);
    store.entries = entries;
    store.dirty = true;
    store.flush_now();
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
    let path = read_dedup_store_path()?;
    let mut store = persisted_dedup_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    store.lookup(&path, thread_id, scope, canon, start, end, mtime, len)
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
    let Some(path) = read_dedup_store_path() else {
        return;
    };
    let entry = PersistedReadEntry {
        thread_id: thread_id.to_string(),
        scope: scope.to_string(),
        canon: canon.to_string(),
        start,
        end,
        mtime,
        len,
        updated_ms: now_epoch_ms(),
    };
    let flushed_now = {
        let mut store = persisted_dedup_store()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        store.record(&path, entry, PERSISTED_DEDUP_DEBOUNCE)
    };
    if !flushed_now {
        notify_persisted_dedup_flusher();
    }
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
    if let Some(store_path) = read_dedup_store_path() {
        let mut store = persisted_dedup_store()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        store.invalidate(&store_path, matches_canon);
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

    #[test]
    fn thread_epoch_dedup_scopes_persist_across_t1_to_t2_and_isolate_epochs() {
        assert_eq!(
            resolve_dedup_scope(false, Some("ClaudeCode:thread:t1:e0"), Some("t1"), None),
            ("ClaudeCode:thread:t1:e0".into(), true)
        );
        assert_eq!(
            resolve_dedup_scope(false, None, Some("t1"), Some("2")),
            ("thread:t1:e2".into(), true)
        );
        assert_eq!(
            resolve_dedup_scope(false, Some("turn:abc"), Some("t1"), None),
            ("turn:abc".into(), false)
        );
        assert_eq!(
            resolve_dedup_scope(true, Some("ClaudeCode:thread:t1:e0"), Some("t1"), None),
            (String::new(), false)
        );
    }

    #[test]
    fn persisted_dedup_store_caches_by_mtime_and_debounces_dirty_writes() {
        let uniq = format!(
            "cockpit_dedup_cache_test_{}_{}.json",
            std::process::id(),
            now_epoch_ms()
        );
        let path = std::env::temp_dir().join(uniq);
        let _ = std::fs::remove_file(&path);

        let mut store = PersistedDedupStore::default();
        let debounce = std::time::Duration::from_secs(60);

        // First record loads (1 disk read) and flushes immediately (last_flush == None -> 1 disk write).
        let e1 = PersistedReadEntry {
            thread_id: "t1".into(),
            scope: "s1".into(),
            canon: "/repo/foo.rs".into(),
            start: 1,
            end: 80,
            mtime: 100,
            len: 2048,
            updated_ms: 1_000,
        };
        assert!(store.record(&path, e1, debounce));
        assert_eq!(store.disk_reads, 1);
        assert_eq!(store.disk_writes, 1);

        // Repeated lookups with unchanged mtime/len must NOT hit disk again.
        for _ in 0..5 {
            assert_eq!(
                store.lookup(&path, "t1", "s1", "/repo/foo.rs", 10, 40, 100, 2048),
                Some((1, 80))
            );
        }
        assert_eq!(store.disk_reads, 1, "cache hit must avoid re-reading JSON");

        // Second record within debounce window stays in RAM (dirty, zero extra disk writes).
        let e2 = PersistedReadEntry {
            thread_id: "t1".into(),
            scope: "s1".into(),
            canon: "/repo/bar.rs".into(),
            start: 1,
            end: 50,
            mtime: 200,
            len: 1024,
            updated_ms: 1_500,
        };
        assert!(!store.record(&path, e2, debounce));
        assert_eq!(store.disk_writes, 1, "debounced record must not rewrite immediately");
        assert_eq!(
            store.lookup(&path, "t1", "s1", "/repo/bar.rs", 1, 50, 200, 1024),
            Some((1, 50))
        );

        // Explicit flush writes dirty state once; subsequent clean flush is a no-op.
        assert!(store.flush_now());
        assert_eq!(store.disk_writes, 2);
        assert!(!store.flush_now());
        assert_eq!(store.disk_writes, 2, "clean store must never rewrite disk");

        // Unmatched invalidation must NOT rewrite disk (dirty-only).
        assert!(!store.invalidate(&path, |c| c == "/repo/other.rs"));
        assert_eq!(store.disk_writes, 2);

        // External write to disk changes length/mtime and triggers reload on next lookup.
        let external = vec![PersistedReadEntry {
            thread_id: "t1".into(),
            scope: "s1".into(),
            canon: "/repo/ext.rs".into(),
            start: 1,
            end: 120,
            mtime: 300,
            len: 4096,
            updated_ms: 2_000,
        }];
        std::fs::write(&path, serde_json::to_string(&external).unwrap()).unwrap();
        assert_eq!(
            store.lookup(&path, "t1", "s1", "/repo/ext.rs", 5, 25, 300, 4096),
            Some((1, 120))
        );
        assert_eq!(store.disk_reads, 2, "external disk change must trigger reload");

        // Matched invalidation removes entry and flushes immediately.
        assert!(store.invalidate(&path, |c| c == "/repo/ext.rs"));
        assert_eq!(store.disk_writes, 3);
        assert_eq!(
            store.lookup(&path, "t1", "s1", "/repo/ext.rs", 5, 25, 300, 4096),
            None
        );

        let _ = std::fs::remove_file(&path);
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

