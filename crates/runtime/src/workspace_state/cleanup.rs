//! Mantenimiento y limpieza periódica de archivos temporales, adjuntos huérfanos y logs.
// cockpit-size: Startup app-data retention policies, orphan attachment scanning, log capping, and cleanup tests share one directory sweep.

use std::path::Path;

use crate::skills::app_data_dir;

use super::backups::prune_old_index_backups;
use super::io::{atomic_write_bytes, backups_dir_in, sessions_dir_in, sessions_trash_dir_in};
use super::split_store::load_workspace_state_in;
use super::sqlite_store::{CleanupRefs, load_cleanup_refs_sqlite_in};
use super::types::AppDataCleanupReport;

fn cleanup_refs_from_state(state: &super::types::SavedWorkspaceState) -> CleanupRefs {
    let mut refs = CleanupRefs::default();
    for thread in &state.threads {
        refs.thread_ids.insert(thread.id.clone());
        for q in &thread.queued_prompts {
            for a in &q.attachments {
                if let Some(name) = Path::new(&a.path).file_name().and_then(|n| n.to_str()) {
                    refs.queued_attachment_names
                        .insert(name.to_ascii_lowercase());
                }
            }
        }
        for turn in &thread.turns {
            for a in &turn.attachments {
                if let Some(name) = Path::new(&a.path).file_name().and_then(|n| n.to_str()) {
                    refs.turn_attachment_names
                        .insert(name.to_ascii_lowercase());
                }
            }
        }
    }
    refs
}

fn load_cleanup_refs_in(app_dir: &Path) -> Option<CleanupRefs> {
    if let Some(refs) = load_cleanup_refs_sqlite_in(app_dir) {
        return Some(refs);
    }
    load_workspace_state_in(app_dir).map(|ws| cleanup_refs_from_state(&ws))
}

/// Limpia archivos `.tmp*` huérfanos, sesiones/checkpoints/jobs caducados, adjuntos
/// no referenciados y logs sobredimensionados en `app_data_dir()`. Seguro fuera del hilo UI.
pub fn cleanup_app_data() -> AppDataCleanupReport {
    let dir = app_data_dir();
    let mut report = AppDataCleanupReport::default();

    // 1. Archivos `.tmp*` huérfanos con más de 5 minutos (raíz, `sessions/` y `active_sessions/`).
    report.removed_tmp_files = prune_orphaned_tmp_files(&dir, 300)
        + prune_orphaned_tmp_files(&sessions_dir_in(&dir), 300)
        + prune_orphaned_tmp_files(&dir.join("active_sessions"), 300);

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

    // 5. Limpieza automática de imágenes de chat > 48h, adjuntos huérfanos, sesiones huérfanas y
    //    `cockpit_brain.db` leyendo solo IDs y nombres de adjuntos desde SQLite (evita la 4ª copia
    //    completa del historial en RAM a T+15s).
    let cleanup_refs = load_cleanup_refs_in(&dir);
    report.pruned_expired_images = prune_expired_chat_images_with_refs(
        &dir,
        crate::attachments::DEFAULT_IMAGE_RETENTION_SECS,
        cleanup_refs.as_ref(),
    );

    // 5b. Adjuntos no-imagen o huérfanos en staging sin referencia (> 7d con disco bajo, > 14d normal).
    let attach_max_age = if low_disk { 7 * 86_400 } else { 14 * 86_400 };
    report.pruned_attachments =
        prune_unreferenced_attachments_with_refs(&dir, attach_max_age, cleanup_refs.as_ref());

    // 5c. Purgar solo archivos `sessions/<id>.jsonl(.bak)` huérfanos cuyo hilo ya no existe en el índice.
    let _ = prune_orphaned_session_files_with_refs(&dir, cleanup_refs.as_ref());

    // 6. Recortar `self-update.log`, `crash.log`, `console-catcher.log` y `usage_events.jsonl`.
    if cap_log_file(&dir.join("self-update.log"), 256 * 1024, 128 * 1024) {
        report.truncated_logs += 1;
    }
    if cap_log_file(&dir.join("crash.log"), 256 * 1024, 128 * 1024) {
        report.truncated_logs += 1;
    }
    if cap_log_file(&dir.join("console-catcher.log"), 256 * 1024, 128 * 1024) {
        report.truncated_logs += 1;
    }
    if cap_jsonl_lines(&dir.join("usage_events.jsonl"), 2 * 1024 * 1024, 3_000) {
        report.truncated_logs += 1;
    }

    // 7. Purgar papelera de sesiones, snapshots de compactación antiguos, updates viejos,
    //    settings combinatorios AGY >7d, cachés efímeros de perfiles Chrome >50 MB,
    //    delegados antiguos, historial local sobredimensionado e índices corruptos.
    let trash_max_age = if low_disk { 7 * 86_400 } else { 14 * 86_400 };
    let compact_max_age = if low_disk { 3 * 86_400 } else { 7 * 86_400 };
    let _ = prune_old_files_by_age(&dir.join("compaction-snapshots"), compact_max_age);
    let _ = prune_old_files_by_age(&sessions_trash_dir_in(&dir), trash_max_age);
    // Use 5s min age for already-installed/older updates so the T+15s startup cleanup reclaims
    // freshly applied OTA staging folders immediately instead of losing a 15s-vs-60s race.
    let _ = prune_stale_updates(&dir.join("updates"), crate::updater::CURRENT_VERSION, 5);
    let _ = prune_stale_agy_settings(&dir, 3 * 86_400);
    let _ = prune_browser_profile_caches(&dir, 12 * 1024 * 1024);
    let _ = super::storage_opt::prune_extra_caches_in(&dir, low_disk);
    let _ = super::storage_opt::compress_legacy_session_backups_in(&dir);
    let _ = crate::local_history::compress_legacy_snapshots_in(&dir.join("local-file-history-v1"));
    let _ = prune_dir_size_cap(&dir.join("local-file-history-v1"), 64 * 1024 * 1024, 14 * 86_400);
    // Retirar `workspace_state.json` heredado (>7d) si SQLite WAL e índice JSON ya existen.
    let legacy_json = dir.join("workspace_state.json");
    if legacy_json.is_file()
        && super::sqlite_store::workspace_db_path_in(&dir).is_file()
        && dir.join("workspace_index.json").is_file()
        && let Some(cutoff) =
            std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(7 * 86_400))
        && std::fs::metadata(&legacy_json)
            .ok()
            .and_then(|m| m.modified().ok())
            .is_some_and(|t| t < cutoff)
    {
        let _ = std::fs::remove_file(&legacy_json);
    }
    let bdir = backups_dir_in(&dir);
    prune_old_index_backups(&bdir, 15);
    let _ = prune_old_corrupt_backups(&bdir, trash_max_age);
    let _ = prune_old_files_by_age(&bdir.join("sessions-corrupt"), trash_max_age);
    let _ = prune_old_files_by_age(&bdir.join("sessions-shrink"), trash_max_age);

    // 8. Limpiar copias antiguas `bin/cockpit-{mcp,exec,shim}.{old,staging}.*` (> 60s) que no estén en uso.
    let _ = prune_stale_mcp_backups(&dir.join("bin"), 60);

    // 9. Compactar WAL y páginas libres de `workspace.db` y `cockpit_brain.db`.
    super::sqlite_store::compact_workspace_db_in(&dir);
    let active_thread_ids = cleanup_refs.as_ref().map(|r| &r.thread_ids);
    crate::memory_db::compact_brain_db_in(&dir, active_thread_ids);

    report
}

fn prune_stale_updates(updates_dir: &Path, current_version: &str, min_age_secs: u64) -> usize {
    let Ok(rd) = std::fs::read_dir(updates_dir) else {
        return 0;
    };
    let now = std::time::SystemTime::now();
    let cutoff_recent = now.checked_sub(std::time::Duration::from_secs(min_age_secs));
    let cutoff_stale_dir = now.checked_sub(std::time::Duration::from_secs(7 * 86_400));
    let cutoff_stray_file = now.checked_sub(std::time::Duration::from_secs(86_400));
    let mut removed = 0usize;

    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);

        if meta.is_file() {
            let expired = if lower.starts_with("cockpit-updater.") {
                cutoff_recent.is_some_and(|c| mtime < c)
            } else {
                cutoff_stray_file.is_some_and(|c| mtime < c)
            };
            if expired && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        } else if meta.is_dir() && lower.starts_with('v') {
            // Avoid deleting a directory that was just written seconds ago (e.g. active extraction).
            let mut newest = mtime;
            if let Ok(sub) = std::fs::read_dir(&path) {
                for child in sub.flatten() {
                    if let Ok(cm) = child.metadata()
                        && let Ok(t) = cm.modified()
                        && t > newest
                    {
                        newest = t;
                    }
                }
            }
            let already_installed_or_older =
                !crate::updater::is_newer_semver(current_version, &name);
            let should_remove = (already_installed_or_older
                && cutoff_recent.is_some_and(|c| newest < c))
                || cutoff_stale_dir.is_some_and(|c| newest < c);
            if should_remove && std::fs::remove_dir_all(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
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
        let is_stale_backup = name.starts_with("cockpit-mcp.old.")
            || name.starts_with("cockpit-mcp.staging.")
            || name.starts_with("cockpit-exec.old.")
            || name.starts_with("cockpit-exec.staging.")
            || name.starts_with("cockpit-shim.old.")
            || name.starts_with("cockpit-shim.staging.")
            || name.contains(".old.")
            || name.ends_with(".running.old");
        if !is_stale_backup {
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
        if !name.starts_with("workspace_index.corrupt.")
            && !name.starts_with("workspace.db.corrupt.")
        {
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

// Pending files live in the separate draft index, including the original
// composer parked underneath an active queue edit. Skip pruning if unreadable.
fn draft_attachment_names(app_dir: &Path) -> Option<std::collections::HashSet<String>> {
    let mut names = std::collections::HashSet::new();
    let bytes = match std::fs::read(app_dir.join("chat_drafts.json")) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(names),
        Err(_) => return None,
    };
    let drafts: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    for section in ["chat_materials", "project_materials", "edits"] {
        let Some(entries) = drafts.get(section) else { continue; };
        for value in entries.as_object()?.values() {
            let chips = if section == "edits" { value.get("original")? } else { value };
            for file in chips.get("files")?.as_array()? {
                let path = Path::new(file.get("path")?.as_str()?);
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    names.insert(name.to_ascii_lowercase());
                }
            }
        }
    }
    Some(names)
}

/// Elimina imágenes en `attachments/` más antiguas que `max_age_secs` (48h por defecto)
/// para evitar acumulación de miles de capturas en conversaciones largas.
/// Protege siempre: (1) imágenes marcadas como favoritas (`favorite_images.json`) y
/// (2) imágenes adjuntas en prompts en cola todavía no enviados.
pub fn prune_expired_chat_images_in(app_dir: &Path, max_age_secs: u64) -> usize {
    let refs = load_cleanup_refs_in(app_dir);
    prune_expired_chat_images_with_refs(app_dir, max_age_secs, refs.as_ref())
}

fn prune_expired_chat_images_with_refs(
    app_dir: &Path,
    max_age_secs: u64,
    refs: Option<&CleanupRefs>,
) -> usize {
    let attach_dir = app_dir.join("attachments");
    let Ok(entries) = std::fs::read_dir(&attach_dir) else {
        return 0;
    };
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let favorites = crate::attachments::load_favorite_images_in(app_dir);
    let Some(mut queued) = draft_attachment_names(app_dir) else { return 0; };
    if let Some(refs) = refs {
        queued.extend(refs.queued_attachment_names.iter().cloned());
    }
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !crate::attachments::is_image_path(&path) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if crate::attachments::is_favorite_image(&favorites, &path) {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if queued.contains(&fname) {
            continue;
        }
        if meta.modified().is_ok_and(|mtime| mtime < cutoff)
            && std::fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

#[cfg_attr(not(test), allow(dead_code))]
fn prune_unreferenced_attachments(app_dir: &Path, max_age_secs: u64) -> usize {
    let refs = load_cleanup_refs_in(app_dir);
    prune_unreferenced_attachments_with_refs(app_dir, max_age_secs, refs.as_ref())
}

fn prune_unreferenced_attachments_with_refs(
    app_dir: &Path,
    max_age_secs: u64,
    refs: Option<&CleanupRefs>,
) -> usize {
    let attach_dir = app_dir.join("attachments");
    let Ok(entries) = std::fs::read_dir(&attach_dir) else {
        return 0;
    };
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let Some(mut referenced) = draft_attachment_names(app_dir) else { return 0; };
    if let Some(refs) = refs {
        referenced.extend(refs.turn_attachment_names.iter().cloned());
        referenced.extend(refs.queued_attachment_names.iter().cloned());
    }
    let favorites = crate::attachments::load_favorite_images_in(app_dir);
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
        if crate::attachments::is_favorite_image(&favorites, &entry.path()) {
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

pub(super) fn cap_jsonl_lines(path: &Path, max_bytes: u64, keep_lines: usize) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() <= max_bytes {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() <= keep_lines {
        return false;
    }
    let start = lines.len().saturating_sub(keep_lines);
    let mut out = String::new();
    for line in &lines[start..] {
        out.push_str(line);
        out.push('\n');
    }
    atomic_write_bytes(path, out.as_bytes()).is_ok()
}

#[cfg_attr(not(test), allow(dead_code))]
fn prune_old_files_keeping_newest(dir: &Path, max_age_secs: u64, keep_newest: usize) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(max_age_secs));
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            files.push((mtime, entry.path()));
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut removed = 0usize;
    for (idx, (mtime, path)) in files.into_iter().enumerate() {
        if idx >= keep_newest && cutoff.is_none_or(|c| mtime < c) && std::fs::remove_file(path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_dir_size_cap(dir: &Path, max_bytes: u64, max_age_secs: u64) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(max_age_secs));
    let mut buckets: Vec<(std::time::SystemTime, u64, std::path::PathBuf, bool)> = Vec::new();
    let mut total_bytes = 0u64;
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let (mtime, size) = if is_dir {
            let mut sum = 0u64;
            let mut newest = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            if let Ok(sub) = std::fs::read_dir(&path) {
                for f in sub.flatten() {
                    if let Ok(fm) = f.metadata() {
                        sum = sum.saturating_add(fm.len());
                        if let Ok(t) = fm.modified()
                            && t > newest
                        {
                            newest = t;
                        }
                    }
                }
            }
            (newest, sum)
        } else {
            (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len())
        };
        total_bytes = total_bytes.saturating_add(size);
        buckets.push((mtime, size, path, is_dir));
    }
    buckets.sort_by(|a, b| a.0.cmp(&b.0)); // oldest first
    let mut removed = 0usize;
    for (mtime, size, path, is_dir) in buckets {
        let too_old = cutoff.is_some_and(|c| mtime < c);
        if !too_old && total_bytes <= max_bytes {
            break;
        }
        let ok = if is_dir {
            std::fs::remove_dir_all(&path).is_ok()
        } else {
            std::fs::remove_file(&path).is_ok()
        };
        if ok {
            total_bytes = total_bytes.saturating_sub(size);
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_files_survive_both_cleanup_passes_and_unreadable_index() {
        let dir = tempfile::tempdir().unwrap();
        let attach = dir.path().join("attachments");
        std::fs::create_dir(&attach).unwrap();
        for name in ["draft.png", "project.pdf", "parked.png", "unclaimed.txt"] {
            std::fs::write(attach.join(name), "test").unwrap();
        }
        let index = dir.path().join("chat_drafts.json");
        let data = serde_json::json!({
            "chat_materials": {"a": {"files": [{"path": attach.join("draft.png")}]}},
            "project_materials": {"p": {"files": [{"path": attach.join("project.pdf")}]}},
            "edits": {"a": {"original": {"files": [{"path": attach.join("parked.png")}]}}}
        });
        std::fs::write(&index, "{").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
        assert_eq!(prune_expired_chat_images_in(dir.path(), 0), 0);
        assert_eq!(prune_unreferenced_attachments(dir.path(), 0), 0);
        std::fs::write(&index, data.to_string()).unwrap();
        assert_eq!(prune_expired_chat_images_in(dir.path(), 0), 0);
        assert_eq!(prune_unreferenced_attachments(dir.path(), 0), 1);
        assert!(!attach.join("unclaimed.txt").exists());
        assert!(attach.join("draft.png").exists());
        assert!(attach.join("project.pdf").exists());
        assert!(attach.join("parked.png").exists());
    }

    #[test]
    fn prune_expired_chat_images_protects_favorites_and_non_images() {
        let dir = tempfile::tempdir().unwrap();
        let attach = dir.path().join("attachments");
        std::fs::create_dir_all(&attach).unwrap();
        let old_img = attach.join("old-temp.png");
        let fav_img = attach.join("old-fav.png");
        let doc = attach.join("notes.pdf");
        std::fs::write(&old_img, b"png").unwrap();
        std::fs::write(&fav_img, b"png").unwrap();
        std::fs::write(&doc, b"pdf").unwrap();

        let mut favs = std::collections::HashSet::new();
        assert!(crate::attachments::toggle_favorite_image_in(
            dir.path(),
            &mut favs,
            &fav_img
        ));

        // max_age_secs = 0 prunes every non-favorite image whose mtime < now.
        std::thread::sleep(std::time::Duration::from_millis(25));
        let removed = prune_expired_chat_images_in(dir.path(), 0);
        assert_eq!(removed, 1);
        assert!(!old_img.exists(), "expired non-favorite image must be removed");
        assert!(fav_img.exists(), "favorite image must be protected");
        assert!(doc.exists(), "non-image attachment must not be pruned as image");
    }

    #[test]
    fn prune_stale_updates_removes_updaters_and_installed_versions_but_keeps_newer() {
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        std::fs::create_dir_all(updates.join("v0.2.171/extracted")).unwrap();
        std::fs::create_dir_all(updates.join("v0.2.170")).unwrap();
        std::fs::create_dir_all(updates.join("v0.2.175/extracted")).unwrap();
        std::fs::write(updates.join("cockpit-updater.7632.exe"), b"helper").unwrap();
        std::fs::write(updates.join("v0.2.171/extracted/orchestrator-ui.exe"), b"ui").unwrap();
        std::fs::write(updates.join("v0.2.175/extracted/orchestrator-ui.exe"), b"next").unwrap();

        std::thread::sleep(std::time::Duration::from_millis(25));
        let removed = prune_stale_updates(&updates, "0.2.171", 0);
        assert_eq!(removed, 3);
        assert!(!updates.join("cockpit-updater.7632.exe").exists());
        assert!(!updates.join("v0.2.171").exists());
        assert!(!updates.join("v0.2.170").exists());
        assert!(
            updates.join("v0.2.175").exists(),
            "staged update newer than current version must be preserved"
        );
    }

    #[test]
    fn prune_stale_mcp_backups_removes_old_and_staging_for_mcp_and_shim() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in [
            "cockpit-mcp.exe",
            "cockpit-shim.exe",
            "cockpit-mcp.old.7860.1798.exe",
            "cockpit-mcp.staging.12.99.exe",
            "cockpit-shim.old.42.100.exe",
            "cockpit-shim.staging.42.100.exe",
        ] {
            std::fs::write(bin.join(name), b"bin").unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        let removed = prune_stale_mcp_backups(&bin, 0);
        assert_eq!(removed, 4);
        assert!(bin.join("cockpit-mcp.exe").exists());
        assert!(bin.join("cockpit-shim.exe").exists());
        assert!(!bin.join("cockpit-mcp.old.7860.1798.exe").exists());
        assert!(!bin.join("cockpit-shim.old.42.100.exe").exists());
    }

    #[test]
    fn prune_stale_agy_settings_and_browser_caches_preserve_cookies_and_active_files() {
        let dir = tempfile::tempdir().unwrap();
        let stale_agy = dir.path().join("agy-bridges-blender_cockpit.json");
        let keep_json = dir.path().join("workspace_index.json");
        std::fs::write(&stale_agy, "{}").unwrap();
        std::fs::write(&keep_json, "{}").unwrap();

        let prof = dir.path().join("browser-profile");
        let cache = prof.join("Default").join("Cache");
        let cookies = prof.join("Default").join("Cookies");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("data_0"), vec![0u8; 4096]).unwrap();
        std::fs::write(&cookies, b"session-cookie").unwrap();

        std::thread::sleep(std::time::Duration::from_millis(25));
        assert_eq!(prune_stale_agy_settings(dir.path(), 0), 1);
        assert!(!stale_agy.exists());
        assert!(keep_json.exists());

        assert!(prune_browser_profile_caches(dir.path(), 1024) >= 1);
        assert!(!cache.exists(), "ephemeral Cache dir should be pruned above cap");
        assert!(cookies.exists(), "Cookies must NEVER be deleted");
    }
}

/// Prunes combinatorial `agy-bridges-*.json` / `agy-ro-*.json` / `agy-edit-bridges-*.json` /
/// `lean-agy-*.json` / `coord-agy-*.json` generated in `app_data_dir()` once older than `max_age_secs`.
fn prune_stale_agy_settings(app_dir: &Path, max_age_secs: u64) -> usize {
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(app_dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_agy_cfg = name.ends_with(".json")
            && (name.starts_with("agy-bridges-")
                || name.starts_with("agy-ro-")
                || name.starts_with("agy-edit-")
                || name.starts_with("agy-turbo-")
                || name.starts_with("agy-readonly-")
                || name.starts_with("lean-agy-")
                || name.starts_with("coord-agy-")
                || name.starts_with("coord-lean-agy-"));
        if !is_agy_cfg {
            continue;
        }
        if entry
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .is_some_and(|t| t < cutoff)
            && std::fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    stack.push(p);
                } else {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    total
}

/// Trims ONLY ephemeral HTTP/GPU/Shader/Code cache subdirs inside Chromium/WebView2 profiles once a
/// profile exceeds `profile_threshold_bytes`. Never touches Cookies, Login Data, Local Storage, or Preferences.
fn prune_browser_profile_caches(app_dir: &Path, profile_threshold_bytes: u64) -> usize {
    const PROFILES: &[&str] = &[
        "browser-profile",
        "browser-assistant-profile",
        "browser-work-profile",
        "playwright-work-profile",
    ];
    const EPHEMERAL_SUBDIRS: &[&str] = &[
        "Default/Cache",
        "Default/Code Cache",
        "Default/GPUCache",
        "Default/DawnGraphiteCache",
        "Default/DawnWebGPUCache",
        "Default/Service Worker/CacheStorage",
        "Default/Service Worker/ScriptCache",
        "GrShaderCache",
        "ShaderCache",
        "GraphiteDawnCache",
        "GPUPersistentCache",
        "BrowserMetrics",
        "component_crx_cache",
        "ActorSafetyLists",
        "EBWebView/Default/Cache",
        "EBWebView/Default/Code Cache",
        "EBWebView/Default/GPUCache",
        "EBWebView/Default/DawnGraphiteCache",
        "EBWebView/Default/DawnWebGPUCache",
        "EBWebView/Default/Service Worker/CacheStorage",
        "EBWebView/Default/Service Worker/ScriptCache",
        "EBWebView/GrShaderCache",
        "EBWebView/ShaderCache",
        "EBWebView/GraphiteDawnCache",
        "EBWebView/GPUPersistentCache",
        "EBWebView/BrowserMetrics",
        "EBWebView/component_crx_cache",
    ];
    const EPHEMERAL_FILES: &[&str] = &[
        "BrowserMetrics-spare.pma",
        "CrashpadMetrics.pma",
        "CrashpadMetrics-active.pma",
        "EBWebView/BrowserMetrics-spare.pma",
        "EBWebView/CrashpadMetrics-active.pma",
    ];
    let mut removed = 0usize;
    for prof in PROFILES {
        let root = app_dir.join(prof);
        if !root.is_dir() || dir_size_bytes(&root) <= profile_threshold_bytes {
            continue;
        }
        for rel in EPHEMERAL_SUBDIRS {
            let target = root.join(rel);
            if target.is_dir() && std::fs::remove_dir_all(&target).is_ok() {
                removed += 1;
            }
        }
        for rel in EPHEMERAL_FILES {
            let target = root.join(rel);
            if target.is_file() && std::fs::remove_file(&target).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// Removes ONLY orphaned `sessions/<id>.jsonl` / `.jsonl.bak` files whose thread ID is no longer
/// present in the loaded workspace state (active threads always keep their `.jsonl` + `.jsonl.bak`).
fn prune_orphaned_session_files_with_refs(
    app_dir: &Path,
    refs: Option<&CleanupRefs>,
) -> usize {
    let Some(refs) = refs else {
        return 0;
    };
    if refs.thread_ids.is_empty() {
        return 0;
    }
    let live_ids = &refs.thread_ids;
    let sdir = sessions_dir_in(app_dir);
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(24 * 3600))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(&sdir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let tid = name
            .strip_suffix(".jsonl.bak")
            .or_else(|| name.strip_suffix(".jsonl"));
        let Some(tid) = tid else {
            continue;
        };
        if live_ids.contains(tid) {
            continue;
        }
        if entry
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .is_some_and(|t| t < cutoff)
            && std::fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}
