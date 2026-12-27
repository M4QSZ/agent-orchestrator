use super::*;

static STORE_LOCK: Mutex<()> = Mutex::new(());
const APPROVALS_FILE: &str = "pending_approvals.json";
const PERMANENT_APPROVALS_FILE: &str = "permanent_approvals.json";
const APPROVALS_LOCK_FILE: &str = ".approvals.lock";
const MAX_STORED_APPROVALS: usize = 48;
const PRUNE_AGE_MS: i64 = 5 * 60 * 1000;

fn store_path_in(dir: &Path) -> PathBuf {
    dir.join(APPROVALS_FILE)
}

fn permanent_store_path_in(dir: &Path) -> PathBuf {
    dir.join(PERMANENT_APPROVALS_FILE)
}

fn acquire_cross_process_lock(dir: &Path) -> Option<std::fs::File> {
    let _ = std::fs::create_dir_all(dir);
    let lock_path = dir.join(APPROVALS_LOCK_FILE);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .ok()?;
    let _ = file.lock();
    Some(file)
}

pub(super) fn with_store_lock<T>(dir: &Path, f: impl FnOnce() -> T) -> T {
    let _mem_guard = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _file_lock = acquire_cross_process_lock(dir);
    f()
}

pub(super) fn load_store_in(dir: &Path) -> ApprovalStore {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::SystemTime;

    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Option<(SystemTime, u64)>, ApprovalStore)>>> =
        OnceLock::new();
    let path = store_path_in(dir);
    let stamp = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok().map(|t| (t, m.len())));
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some((prev_stamp, store)) = guard.get(&path)
        && *prev_stamp == stamp
    {
        return store.clone();
    }
    let loaded: ApprovalStore = if stamp.is_some() {
        std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    } else {
        ApprovalStore::default()
    };
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 16 && !guard.contains_key(&path) {
            guard.clear();
        }
        guard.insert(path, (stamp, loaded.clone()));
    }
    loaded
}

pub(super) fn load_permanent_store_in(dir: &Path) -> PermanentApprovalStore {
    let path = permanent_store_path_in(dir);
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub(super) fn save_permanent_store_in(dir: &Path, store: &mut PermanentApprovalStore) -> Result<(), String> {
    if store.forever_allow_prefixes.len() > MAX_PERMANENT_PREFIXES {
        let drop_n = store.forever_allow_prefixes.len() - MAX_PERMANENT_PREFIXES;
        store.forever_allow_prefixes.drain(0..drop_n);
    }
    let bytes = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    let path = permanent_store_path_in(dir);
    atomic_write_bytes(&path, &bytes).map_err(|e| e.to_string())
}

pub(super) fn save_store_in(dir: &Path, store: &mut ApprovalStore) -> Result<(), String> {
    let cutoff = now_ms() - PRUNE_AGE_MS;
    store.items.retain(|it| it.created_at_ms >= cutoff);
    if store.items.len() > MAX_STORED_APPROVALS {
        let drop_n = store.items.len() - MAX_STORED_APPROVALS;
        store.items.drain(0..drop_n);
    }
    if store.session_allow_prefixes.len() > MAX_SESSION_PREFIXES {
        let drop_n = store.session_allow_prefixes.len() - MAX_SESSION_PREFIXES;
        store.session_allow_prefixes.drain(0..drop_n);
    }
    let bytes = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    let path = store_path_in(dir);
    let mut last_err = String::new();
    for attempt in 0..5 {
        match atomic_write_bytes(&path, &bytes) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
    Err(last_err)
}
