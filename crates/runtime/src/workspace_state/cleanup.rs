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

    // 5. Limpieza automática de imágenes de chat > 48h (protegiendo siempre las marcadas como ★ Favoritas
    //    y las que están en prompts en cola pendientes de envío).
    report.pruned_expired_images = prune_expired_chat_images_in(
        &dir,
        crate::attachments::DEFAULT_IMAGE_RETENTION_SECS,
    );

    // 5b. Adjuntos no-imagen o huérfanos en staging sin referencia (> 7d con disco bajo, > 14d normal).
    let attach_max_age = if low_disk { 7 * 86_400 } else { 14 * 86_400 };
    report.pruned_attachments = prune_unreferenced_attachments(&dir, attach_max_age);

    // 6. Recortar `self-update.log` y `crash.log` a 128 KB si superan 256 KB.
    if cap_log_file(&dir.join("self-update.log"), 256 * 1024, 128 * 1024) {
        report.truncated_logs += 1;
    }
    if cap_log_file(&dir.join("crash.log"), 256 * 1024, 128 * 1024) {
        report.truncated_logs += 1;
    }

    // 7. Purgar papelera de sesiones, snapshots de compactación antiguos e índices corruptos.
    let trash_max_age = if low_disk { 7 * 86_400 } else { 14 * 86_400 };
    let compact_max_age = if low_disk { 3 * 86_400 } else { 7 * 86_400 };
    let _ = prune_old_files_by_age(&dir.join("compaction-snapshots"), compact_max_age);
    let _ = prune_old_files_by_age(&sessions_trash_dir_in(&dir), trash_max_age);
    let bdir = backups_dir_in(&dir);
    prune_old_index_backups(&bdir, 15);
    let _ = prune_old_corrupt_backups(&bdir, trash_max_age);
    let _ = prune_old_files_by_age(&bdir.join("sessions-corrupt"), trash_max_age);
    let _ = prune_old_files_by_age(&bdir.join("sessions-shrink"), trash_max_age);

    // 8. Limpiar copias antiguas `bin/cockpit-mcp.old.*.exe` (> 1h) que no estén en uso.
    let _ = prune_stale_mcp_backups(&dir.join("bin"), 3600);

    // 9. Compactar WAL y páginas libres de `workspace.db` para minimizar disco y RAM.
    super::sqlite_store::compact_workspace_db_in(&dir);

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
    if let Some(state) = load_workspace_state_in(app_dir) {
        for thread in &state.threads {
            for q in &thread.queued_prompts {
                for a in &q.attachments {
                    if let Some(name) = Path::new(&a.path).file_name().and_then(|n| n.to_str()) {
                        queued.insert(name.to_ascii_lowercase());
                    }
                }
            }
        }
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
    let Some(mut referenced) = draft_attachment_names(app_dir) else { return 0; };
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
}
