//! Rotación de respaldos de `workspace_index.json` (`.bak` y hasta 15 instantáneas `.json.gz`).

use std::path::{Path, PathBuf};

use chrono::Utc;

use super::io::{atomic_write_bytes_inner, backups_dir_in, workspace_index_bak_path_in};

/// Caché en memoria del último `workspace_index.json` persistido para evitar releer y
/// deserializar el índice completo en cada rotación de respaldos.
#[derive(Default)]
pub(super) struct IndexBackupCache {
    pub last_bytes: Option<Vec<u8>>,
    pub last_thread_count: Option<usize>,
    pub last_durable: bool,
    pub last_periodic_at: Option<std::time::Instant>,
}

#[derive(serde::Deserialize)]
struct IndexThreadCountOnly {
    #[serde(default)]
    threads: Vec<serde::de::IgnoredAny>,
}

/// Garantiza que `workspace_index.json.bak` exista cuando se omite reescribir un índice idéntico.
pub(super) fn ensure_index_backup_exists(base_dir: &Path, current_bytes: &[u8]) {
    let bak_path = workspace_index_bak_path_in(base_dir);
    if !bak_path.is_file() && !current_bytes.is_empty() {
        let _ = atomic_write_bytes_inner(&bak_path, current_bytes, true);
    }
}

#[allow(dead_code)]
pub(super) fn rotate_index_backups(
    base_dir: &Path,
    new_bytes: &[u8],
    new_thread_count: usize,
    durable: bool,
) {
    rotate_index_backups_cached(base_dir, new_bytes, new_thread_count, durable, None);
}

pub(super) fn rotate_index_backups_cached(
    base_dir: &Path,
    new_bytes: &[u8],
    new_thread_count: usize,
    durable: bool,
    mut cache: Option<&mut IndexBackupCache>,
) {
    let owned_prev: Vec<u8>;
    let (prev_bytes, prev_thread_count): (&[u8], usize) =
        if let Some(c) = cache.as_deref()
            && let (Some(bytes), Some(count)) = (c.last_bytes.as_deref(), c.last_thread_count)
        {
            if bytes.is_empty() || bytes == new_bytes {
                return;
            }
            (bytes, count)
        } else {
            let index_path = base_dir.join("workspace_index.json");
            let Ok(bytes) = std::fs::read(&index_path) else {
                return;
            };
            if bytes.is_empty() || bytes == new_bytes {
                return;
            }
            let Ok(meta) = serde_json::from_slice::<IndexThreadCountOnly>(&bytes) else {
                return;
            };
            let count = meta.threads.len();
            owned_prev = bytes;
            (&owned_prev, count)
        };

    // Mantener siempre el último índice válido conocido en `workspace_index.json.bak`.
    let bak_path = workspace_index_bak_path_in(base_dir);
    let _ = atomic_write_bytes_inner(&bak_path, prev_bytes, durable);

    // Conservar hasta 15 instantáneas con marca de tiempo en `backups/`.
    let bdir = backups_dir_in(base_dir);
    let ts = Utc::now().timestamp();
    let shrunk = prev_thread_count > new_thread_count;
    let changed_count = prev_thread_count != new_thread_count;

    let need_periodic = if shrunk || changed_count {
        true
    } else if let Some(at) = cache.as_deref().and_then(|c| c.last_periodic_at) {
        at.elapsed() >= std::time::Duration::from_secs(600)
    } else {
        let latest_mtime = std::fs::read_dir(&bdir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with("workspace_index-")
                    && (n.ends_with(".json") || n.ends_with(".json.gz"))
            })
            .filter_map(|e| e.metadata().ok()?.modified().ok())
            .max();
        match latest_mtime {
            Some(m) => m
                .elapsed()
                .map(|d| d >= std::time::Duration::from_secs(600))
                .unwrap_or(true),
            None => true,
        }
    };

    if need_periodic && std::fs::create_dir_all(&bdir).is_ok() {
        let fname = if shrunk {
            format!("workspace_index-shrink-{ts}.json.gz")
        } else {
            format!("workspace_index-{ts}.json.gz")
        };
        let mut gz_buf = Vec::with_capacity(prev_bytes.len() / 4 + 64);
        let compressed = {
            use std::io::Write as _;
            let mut enc = flate2::write::GzEncoder::new(&mut gz_buf, flate2::Compression::fast());
            enc.write_all(prev_bytes).is_ok() && enc.finish().is_ok()
        };
        if compressed {
            let _ = atomic_write_bytes_inner(&bdir.join(fname), &gz_buf, durable);
        } else {
            let fallback_name = fname.trim_end_matches(".gz");
            let _ = atomic_write_bytes_inner(&bdir.join(fallback_name), prev_bytes, durable);
        }
        if let Some(c) = cache.as_deref_mut() {
            c.last_periodic_at = Some(std::time::Instant::now());
        }
        prune_old_index_backups(&bdir, 15);
    }
}

pub(super) fn prune_old_index_backups(bdir: &Path, keep_newest: usize) {
    let Ok(rd) = std::fs::read_dir(bdir) else {
        return;
    };
    let mut snaps: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("workspace_index-")
                || (!name.ends_with(".json") && !name.ends_with(".json.gz"))
            {
                return None;
            }
            let mtime = e.metadata().ok()?.modified().ok()?;
            Some((mtime, e.path()))
        })
        .collect();
    snaps.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in snaps.into_iter().skip(keep_newest) {
        let _ = std::fs::remove_file(path);
    }
}
