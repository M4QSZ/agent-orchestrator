//! Bloqueos exclusivos con TTL por archivo (`file_leases/*.json`) usados por `fs_patch`.

use std::path::{Path, PathBuf};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::FileLease;
use super::sessions::normalized;

/// Hash FNV-1a de 64 bits en hexadecimal para nombrar archivos de lock/mensajes de forma segura.
pub(super) fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn leases_dir() -> PathBuf {
    app_data_dir().join("file_leases")
}

fn lease_path(norm_file: &str) -> PathBuf {
    leases_dir().join(format!("{}.json", fnv1a_hex(norm_file)))
}

fn read_lease(file: &Path) -> Option<FileLease> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

/// Adquiere o renueva un lock exclusivo con TTL (`10..=900` s) sobre `file`.
/// Devuelve `Err(holder)` si otro hilo mantiene un lock vigente y `force_override` es `false`.
pub fn acquire_file_lock(
    file: &Path,
    owner_thread: &str,
    owner_run: &str,
    owner_model: &str,
    ttl_secs: i64,
    force_override: bool,
) -> Result<FileLease, FileLease> {
    let norm = normalized(file);
    let lp = lease_path(&norm);
    let now = chrono::Utc::now().timestamp();
    let ttl = ttl_secs.clamp(10, 900);

    if let Some(existing) = read_lease(&lp) {
        if existing.expires_at > now
            && !existing.owner_thread.is_empty()
            && existing.owner_thread != owner_thread
            && !force_override
        {
            return Err(existing);
        }
    }

    let lease = FileLease {
        file: norm,
        owner_thread: owner_thread.to_string(),
        owner_run: owner_run.to_string(),
        owner_model: owner_model.to_string(),
        acquired_at: now,
        expires_at: now + ttl,
    };
    if let Ok(bytes) = serde_json::to_vec(&lease) {
        let _ = atomic_write_bytes(&lp, &bytes);
    }
    Ok(lease)
}

/// Libera el lock sobre `file` si pertenece a `owner_thread` o ya expiró.
pub fn release_file_lock(file: &Path, owner_thread: &str) {
    let lp = lease_path(&normalized(file));
    if let Some(existing) = read_lease(&lp) {
        if existing.owner_thread == owner_thread
            || existing.expires_at <= chrono::Utc::now().timestamp()
        {
            let _ = std::fs::remove_file(&lp);
        }
    }
}

/// Libera todos los locks pertenecientes a `owner_thread` (y purga los expirados).
pub fn release_all_locks_for_thread(owner_thread: &str) {
    let now = chrono::Utc::now().timestamp();
    let Ok(rd) = std::fs::read_dir(leases_dir()) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if let Some(lease) = read_lease(&p) {
            if lease.owner_thread == owner_thread || lease.expires_at <= now {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

/// Devuelve todos los locks vigentes y elimina automáticamente los expirados.
pub fn active_file_locks() -> Vec<FileLease> {
    let now = chrono::Utc::now().timestamp();
    let Ok(rd) = std::fs::read_dir(leases_dir()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if let Some(lease) = read_lease(&p) {
            if lease.expires_at > now {
                out.push(lease);
            } else {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    out
}
