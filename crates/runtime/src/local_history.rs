//! Rolling 3-version local file history stored strictly outside Git repositories
//! under `app_data_dir()/local-file-history-v1/`.
//!
//! Automatically skips sensitive files (`.env`, `.key`, `.pem`, `.sqlite`, `.db`,
//! paths containing `secret`/`credential`) and files larger than 5 MB.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Maximum rotating snapshots kept per tracked file.
pub const MAX_VERSIONS: usize = 3;

/// Maximum file size eligible for local history snapshotting (5 MB).
pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// Metadata for a single saved revision of a file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalFileVersion {
    /// Unique snapshot filename stored inside the per-file history bucket.
    pub snapshot_file: String,
    /// Unix timestamp (seconds) when this snapshot was recorded.
    pub timestamp: i64,
    /// Size in bytes of the snapshot.
    pub size_bytes: u64,
    /// Hex-encoded SHA-256 of the snapshot contents.
    pub sha256: String,
}

/// Persisted bucket metadata for one tracked file path.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackedFileHistory {
    pub original_path: String,
    pub updated_at: i64,
    pub versions: Vec<LocalFileVersion>,
}

/// Root folder for local 3-version file history, outside any Git repository.
pub fn history_root() -> PathBuf {
    crate::skills::app_data_dir().join("local-file-history-v1")
}

/// Returns `true` when `path` must never be snapshotted (secrets, keys, databases, etc.).
pub fn should_skip_path(path: &Path) -> bool {
    if crate::hooks::is_sensitive_path(path) {
        return true;
    }
    let norm = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".env")
        || matches!(
            ext.as_str(),
            "env" | "key" | "pem" | "sqlite" | "sqlite3" | "db" | "db-wal" | "db-shm"
        )
    {
        return true;
    }

    for needle in ["secret", "secrets", "credential", "credentials"] {
        if norm.contains(needle) {
            return true;
        }
    }

    // Never snapshot files already inside our own local history store or `.git/`.
    if norm.contains("/local-file-history-v1/") || norm.contains("/.git/") {
        return true;
    }

    false
}

fn canonical_or_normalized(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn bucket_key(path: &Path) -> String {
    let norm = canonical_or_normalized(path)
        .to_string_lossy()
        .replace('\\', "/");
    let mut hasher = Sha256::new();
    hasher.update(norm.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn bucket_dir_in(store_root: &Path, path: &Path) -> PathBuf {
    store_root.join(bucket_key(path))
}

fn load_bucket(bucket_dir: &Path) -> Option<TrackedFileHistory> {
    let raw = fs::read_to_string(bucket_dir.join("meta.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_bucket(bucket_dir: &Path, hist: &TrackedFileHistory) -> Result<(), String> {
    fs::create_dir_all(bucket_dir).map_err(|e| format!("create_dir_all: {e}"))?;
    let json = serde_json::to_string_pretty(hist).map_err(|e| e.to_string())?;
    fs::write(bucket_dir.join("meta.json"), json).map_err(|e| e.to_string())
}

/// Records the current on-disk bytes of `path` into the rolling 3-version local history
/// before an edit overwrites it. Returns `Ok(true)` if a new snapshot was saved,
/// `Ok(false)` if skipped (missing, excluded, >5MB, or unchanged from latest snapshot).
pub fn record_before_write(path: &Path) -> Result<bool, String> {
    record_before_write_in(&history_root(), path)
}

/// Testable variant storing history under `store_root`.
pub fn record_before_write_in(store_root: &Path, path: &Path) -> Result<bool, String> {
    if should_skip_path(path) {
        return Ok(false);
    }
    let Ok(meta) = fs::metadata(path) else {
        return Ok(false);
    };
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Ok(false);
    }
    let bytes = fs::read(path).map_err(|e| format!("Cannot read `{}`: {e}", path.display()))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Ok(false);
    }

    let canon = canonical_or_normalized(path);
    let digest = sha256_hex(&bytes);
    let bucket_dir = bucket_dir_in(store_root, &canon);
    let mut hist = load_bucket(&bucket_dir).unwrap_or_else(|| TrackedFileHistory {
        original_path: canon.to_string_lossy().into_owned(),
        updated_at: 0,
        versions: Vec::new(),
    });

    if hist.versions.first().is_some_and(|v| v.sha256 == digest) {
        return Ok(false);
    }

    fs::create_dir_all(&bucket_dir).map_err(|e| format!("create_dir_all: {e}"))?;
    let now_ts = chrono::Utc::now().timestamp();
    let now_nanos = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0);
    let mut gz_buf = Vec::with_capacity(bytes.len() / 3 + 32);
    let compressed_ok = {
        let mut enc = flate2::write::GzEncoder::new(&mut gz_buf, flate2::Compression::fast());
        enc.write_all(&bytes).is_ok() && enc.finish().is_ok()
    };
    let (snap_name, payload): (String, &[u8]) = if compressed_ok && gz_buf.len() + 16 < bytes.len() {
        (format!("v_{now_ts}_{now_nanos}_{}.bak.gz", &digest[..8]), &gz_buf)
    } else {
        (format!("v_{now_ts}_{now_nanos}_{}.bak", &digest[..8]), &bytes)
    };
    fs::write(bucket_dir.join(&snap_name), payload)
        .map_err(|e| format!("Failed writing local history snapshot: {e}"))?;

    hist.original_path = canon.to_string_lossy().into_owned();
    hist.updated_at = now_ts;
    hist.versions.insert(
        0,
        LocalFileVersion {
            snapshot_file: snap_name,
            timestamp: now_ts,
            size_bytes: bytes.len() as u64,
            sha256: digest,
        },
    );

    if hist.versions.len() > MAX_VERSIONS {
        for evicted in hist.versions.drain(MAX_VERSIONS..) {
            let _ = fs::remove_file(bucket_dir.join(&evicted.snapshot_file));
        }
    }

    save_bucket(&bucket_dir, &hist)?;
    Ok(true)
}

/// Lists saved versions for `path`, newest first (index `0` = latest pre-edit snapshot).
pub fn list_versions(path: &Path) -> Vec<LocalFileVersion> {
    list_versions_in(&history_root(), path)
}

/// Testable variant reading history from `store_root`.
pub fn list_versions_in(store_root: &Path, path: &Path) -> Vec<LocalFileVersion> {
    let bucket_dir = bucket_dir_in(store_root, path);
    load_bucket(&bucket_dir)
        .map(|h| h.versions)
        .unwrap_or_default()
}

/// Restores version `idx` (0 = most recent) directly to `path`.
pub fn restore_version(path: &Path, idx: usize) -> Result<LocalFileVersion, String> {
    restore_version_in(&history_root(), path, idx)
}

/// Testable variant restoring from `store_root`.
pub fn restore_version_in(
    store_root: &Path,
    path: &Path,
    idx: usize,
) -> Result<LocalFileVersion, String> {
    let canon = canonical_or_normalized(path);
    let bucket_dir = bucket_dir_in(store_root, &canon);
    let hist = load_bucket(&bucket_dir)
        .ok_or_else(|| format!("No local history found for `{}`", path.display()))?;
    let ver = hist
        .versions
        .get(idx)
        .cloned()
        .ok_or_else(|| format!("Local history version index {idx} out of range"))?;
    let snap_path = bucket_dir.join(&ver.snapshot_file);
    let raw = fs::read(&snap_path)
        .map_err(|e| format!("Failed reading snapshot `{}`: {e}", ver.snapshot_file))?;
    let bytes = if ver.snapshot_file.ends_with(".gz") {
        let mut dec = flate2::read::GzDecoder::new(raw.as_slice());
        let mut out = Vec::with_capacity(ver.size_bytes as usize);
        dec.read_to_end(&mut out)
            .map_err(|e| format!("Failed decompressing snapshot `{}`: {e}", ver.snapshot_file))?;
        out
    } else {
        raw
    };
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, &bytes)
        .map_err(|e| format!("Failed restoring `{}`: {e}", path.display()))?;
    Ok(ver)
}

/// Lists recently snapshotted files (optionally filtered to `workspace_root`), newest first.
pub fn list_recent_files(workspace_root: Option<&Path>, limit: usize) -> Vec<TrackedFileHistory> {
    list_recent_files_in(&history_root(), workspace_root, limit)
}

/// Testable variant listing recent files from `store_root`.
pub fn list_recent_files_in(
    store_root: &Path,
    workspace_root: Option<&Path>,
    limit: usize,
) -> Vec<TrackedFileHistory> {
    let Ok(entries) = fs::read_dir(store_root) else {
        return Vec::new();
    };
    let ws_norm = workspace_root.map(|ws| {
        canonical_or_normalized(ws)
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    });
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(hist) = load_bucket(&p) else {
            continue;
        };
        if hist.versions.is_empty() {
            continue;
        }
        if let Some(ref ws) = ws_norm {
            let file_norm = hist.original_path.replace('\\', "/").to_ascii_lowercase();
            if !(file_norm == *ws || file_norm.starts_with(&format!("{ws}/"))) {
                continue;
            }
        }
        items.push(hist);
    }
    items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    items.truncate(limit);
    items
}

/// Comprime en gzip (`.bak.gz`) las instantáneas `.bak` heredadas sin comprimir dentro de `store_root`,
/// actualizando `meta.json` de forma segura (ahorra ~78 % en `local-file-history-v1`).
pub fn compress_legacy_snapshots_in(store_root: &Path) -> usize {
    let Ok(entries) = fs::read_dir(store_root) else {
        return 0;
    };
    let mut converted = 0usize;
    for entry in entries.flatten() {
        let bucket = entry.path();
        if !bucket.is_dir() {
            continue;
        }
        let Some(mut hist) = load_bucket(&bucket) else {
            continue;
        };
        let mut changed = false;
        let mut old_to_remove = Vec::new();
        for ver in &mut hist.versions {
            if ver.snapshot_file.ends_with(".gz") {
                continue;
            }
            let src = bucket.join(&ver.snapshot_file);
            let Ok(raw) = fs::read(&src) else {
                continue;
            };
            if raw.len() < 256 {
                continue;
            }
            let mut gz = Vec::with_capacity(raw.len() / 3 + 32);
            let ok = {
                let mut enc = flate2::write::GzEncoder::new(&mut gz, flate2::Compression::fast());
                enc.write_all(&raw).is_ok() && enc.finish().is_ok()
            };
            if !ok || gz.len() + 16 >= raw.len() {
                continue;
            }
            let new_name = format!("{}.gz", ver.snapshot_file);
            if fs::write(bucket.join(&new_name), &gz).is_ok() {
                old_to_remove.push(src);
                ver.snapshot_file = new_name;
                changed = true;
                converted += 1;
            }
        }
        if changed && save_bucket(&bucket, &hist).is_ok() {
            for old in old_to_remove {
                let _ = fs::remove_file(old);
            }
        }
    }
    converted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_to_three_versions_and_evicts_oldest_from_disk() {
        let store = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        let file = ws.path().join("demo.rs");

        for rev in 1..=4 {
            fs::write(&file, format!("// rev {rev}\n")).unwrap();
            assert!(record_before_write_in(store.path(), &file).unwrap());
        }

        let versions = list_versions_in(store.path(), &file);
        assert_eq!(versions.len(), MAX_VERSIONS);

        // Newest (idx 0) is rev 4, idx 1 is rev 3, idx 2 is rev 2; rev 1 was evicted.
        restore_version_in(store.path(), &file, 0).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "// rev 4\n");

        restore_version_in(store.path(), &file, 2).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "// rev 2\n");

        let bucket = bucket_dir_in(store.path(), &file);
        let bak_count = fs::read_dir(&bucket)
            .unwrap()
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.ends_with(".bak") || n.ends_with(".bak.gz")
            })
            .count();
        assert_eq!(bak_count, MAX_VERSIONS);
    }

    #[test]
    fn compresses_snapshots_and_migrates_legacy_uncompressed_bak() {
        let store = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        let file = ws.path().join("big.rs");
        let body = "pub fn demo() -> &'static str { \"repeated line for gzip compression\" }\n".repeat(40);
        fs::write(&file, &body).unwrap();
        assert!(record_before_write_in(store.path(), &file).unwrap());
        let vers = list_versions_in(store.path(), &file);
        assert_eq!(vers.len(), 1);
        assert!(vers[0].snapshot_file.ends_with(".bak.gz"));
        let gz_size = fs::metadata(bucket_dir_in(store.path(), &file).join(&vers[0].snapshot_file))
            .unwrap()
            .len();
        assert!(gz_size < body.len() as u64 / 3, "gzip should shrink repetitive source");
        fs::write(&file, "overwritten").unwrap();
        restore_version_in(store.path(), &file, 0).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), body);

        // Simulate a legacy uncompressed `.bak` snapshot and verify migration + restore.
        let legacy_file = ws.path().join("legacy.rs");
        let legacy_body = "let legacy = 1234567890;\n".repeat(30);
        let bucket = bucket_dir_in(store.path(), &legacy_file);
        fs::create_dir_all(&bucket).unwrap();
        fs::write(bucket.join("v_1_1_deadbeef.bak"), &legacy_body).unwrap();
        save_bucket(
            &bucket,
            &TrackedFileHistory {
                original_path: canonical_or_normalized(&legacy_file).to_string_lossy().into_owned(),
                updated_at: 1,
                versions: vec![LocalFileVersion {
                    snapshot_file: "v_1_1_deadbeef.bak".into(),
                    timestamp: 1,
                    size_bytes: legacy_body.len() as u64,
                    sha256: sha256_hex(legacy_body.as_bytes()),
                }],
            },
        )
        .unwrap();
        assert_eq!(compress_legacy_snapshots_in(store.path()), 1);
        assert!(!bucket.join("v_1_1_deadbeef.bak").exists());
        assert!(bucket.join("v_1_1_deadbeef.bak.gz").is_file());
        restore_version_in(store.path(), &legacy_file, 0).unwrap();
        assert_eq!(fs::read_to_string(&legacy_file).unwrap(), legacy_body);
    }

    #[test]
    fn skips_sensitive_files_and_files_over_five_megabytes() {
        let store = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();

        for name in [
            ".env",
            ".env.local",
            "server.key",
            "cert.pem",
            "data.sqlite",
            "users.db",
            "my_secrets.json",
            "credentials.yaml",
        ] {
            let p = ws.path().join(name);
            fs::write(&p, "sensitive").unwrap();
            assert!(should_skip_path(&p), "should skip {name}");
            assert!(!record_before_write_in(store.path(), &p).unwrap());
            assert!(list_versions_in(store.path(), &p).is_empty());
        }

        let big = ws.path().join("huge.bin");
        fs::write(&big, vec![b'a'; (MAX_FILE_BYTES as usize) + 16]).unwrap();
        assert!(!record_before_write_in(store.path(), &big).unwrap());
        assert!(list_versions_in(store.path(), &big).is_empty());
    }

    #[test]
    fn restores_previous_version_instantly_and_lists_recent_workspace_files() {
        let store = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        let file = ws.path().join("notes.md");

        fs::write(&file, "first draft").unwrap();
        assert!(record_before_write_in(store.path(), &file).unwrap());
        // Duplicate unchanged write is skipped.
        assert!(!record_before_write_in(store.path(), &file).unwrap());

        fs::write(&file, "second draft").unwrap();
        assert!(record_before_write_in(store.path(), &file).unwrap());

        fs::write(&file, "broken third draft").unwrap();

        let recent = list_recent_files_in(store.path(), Some(ws.path()), 10);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].versions.len(), 2);

        // Restore index 0 -> "second draft", index 1 -> "first draft"
        restore_version_in(store.path(), &file, 0).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "second draft");

        restore_version_in(store.path(), &file, 1).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "first draft");
    }
}
