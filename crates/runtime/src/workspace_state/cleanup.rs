//! Mantenimiento y limpieza periódica de archivos temporales, adjuntos huérfanos y logs.

use std::path::Path;

use crate::skills::app_data_dir;

use super::backups::prune_old_index_backups;
use super::io::{atomic_write_bytes, backups_dir_in, sessions_dir_in, sessions_trash_dir_in};
use super::split_store::load_workspace_state_in;
use super::types::AppDataCleanupReport;

/// Limpia archivos `.tmp*` huérfanos, sesiones/checkpoints/jobs caducados, adjuntos
/// no referenciados y logs sobredimensionados en `app_data_dir()`. Seguro fuera del hilo UI.
pub fn cleanup_app_data() -> AppDataCleanupReport {
    let dir = app_data_dir();
    let mut report = AppDataCleanupReport::default();

    // 1. Archivos `.tmp*` huérfanos con más de 5 minutos (raíz y `sessions/`).
    report.removed_tmp_files =
        prune_orphaned_tmp_files(&dir, 300) + prune_orphaned_tmp_files(&sessions_dir_in(&dir), 300);

    // 2. Sesiones de coordinación inactivas (> 2h).
    crate::coordination::prune_stale_sessions(7200);

    // 3. Checkpoints Git antiguos (más agresivo con disco bajo).
    let low_disk = crate::resource_guard::is_low_disk_pressure();
    report.pruned_checkpoints = if low_disk {
        crate::checkpoints::prune_old_checkpoints(6, 3)
    } else {
        crate::checkpoints::prune_old_checkpoints(12, 7)
    };

    // 4. Jobs terminados en `command_queue` y sus restos `.out`/`.err`/`.cancel`.
    report.pruned_jobs = if low_disk {
        crate::resource_guard::prune_old_jobs(10, 43_200)
    } else {
        crate::resource_guard::prune_old_jobs(20, 86_400)
    };

    // 5. Adjuntos en staging sin referencia (> 7d con disco bajo, > 14d normal).
    let attach_max_age = if low_disk { 7 * 86_400 } else { 14 * 86_400 };
    report.pruned_attachments = prune_unreferenced_attachments(&dir, attach_max_age);

    // 6. Recortar `self-update.log` a 128 KB si supera 256 KB.
    if cap_log_file(&dir.join("self-update.log"), 256 * 1024, 128 * 1024) {
        report.truncated_logs += 1;
    }

    // 7. Purgar papelera de sesiones e índices/sesiones corruptos antiguos.
    let trash_max_age = if low_disk { 7 * 86_400 } else { 14 * 86_400 };
    let _ = prune_old_files_by_age(&sessions_trash_dir_in(&dir), trash_max_age);
    let bdir = backups_dir_in(&dir);
    prune_old_index_backups(&bdir, 15);
    let _ = prune_old_corrupt_backups(&bdir, trash_max_age);
    let _ = prune_old_files_by_age(&bdir.join("sessions-corrupt"), trash_max_age);
    let _ = prune_old_files_by_age(&bdir.join("sessions-shrink"), trash_max_age);

    // 8. Limpiar copias antiguas `bin/cockpit-mcp.old.*.exe` (> 1h) que no estén en uso.
    let _ = prune_stale_mcp_backups(&dir.join("bin"), 3600);

    report
}

fn prune_stale_mcp_backups(bin_dir: &Path, max_age_secs: u64) -> usize {
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(bin_dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with("cockpit-mcp.old.") {
            continue;
        }
        if entry
            .metadata()
            .ok()
            .is_some_and(|m| m.is_file() && m.modified().is_ok_and(|t| t < cutoff))
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_old_files_by_age(dir: &Path, max_age_secs: u64) -> usize {
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file()
            && meta.modified().is_ok_and(|m| m < cutoff)
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_old_corrupt_backups(bdir: &Path, max_age_secs: u64) -> usize {
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(bdir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("workspace_index.corrupt.") {
            continue;
        }
        if entry
            .metadata()
            .ok()
            .is_some_and(|m| m.is_file() && m.modified().is_ok_and(|t| t < cutoff))
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_orphaned_tmp_files(dir: &Path, min_age_secs: u64) -> usize {
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(min_age_secs))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with(".tmp") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if meta.modified().is_ok_and(|mtime| mtime < cutoff)
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_unreferenced_attachments(app_dir: &Path, max_age_secs: u64) -> usize {
    let attach_dir = app_dir.join("attachments");
    let Ok(entries) = std::fs::read_dir(&attach_dir) else {
        return 0;
    };
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let mut referenced = std::collections::HashSet::<String>::new();
    if let Some(state) = load_workspace_state_in(app_dir) {
        for thread in &state.threads {
            for turn in &thread.turns {
                for a in &turn.attachments {
                    if let Some(name) = Path::new(&a.path).file_name().and_then(|n| n.to_str()) {
                        referenced.insert(name.to_ascii_lowercase());
                    }
                }
            }
            for q in &thread.queued_prompts {
                for a in &q.attachments {
                    if let Some(name) = Path::new(&a.path).file_name().and_then(|n| n.to_str()) {
                        referenced.insert(name.to_ascii_lowercase());
                    }
                }
            }
        }
    }
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if referenced.contains(&fname) {
            continue;
        }
        if meta.modified().is_ok_and(|mtime| mtime < cutoff)
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

pub(super) fn cap_log_file(path: &Path, max_bytes: u64, keep_tail_bytes: usize) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() <= max_bytes {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let start = bytes.len().saturating_sub(keep_tail_bytes);
    atomic_write_bytes(path, &bytes[start..]).is_ok()
}
