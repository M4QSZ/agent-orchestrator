//! Poda automática de artefactos Cargo antiguos para Cockpit, Inertia, Cluster, Orbit, Tess y Kepler.
//!
//! Evita que `target/*/incremental/`, `deps/` con hashes obsoletos, perfiles efímeros (`test-fast`,
//! `qa-*`, `stage*`), worktrees `.cockpit/release-*` y binarios `*.old.*`/`*.bak` acumulen decenas
//! de GB tras compilaciones locales repetidas. Nunca elimina ejecutables release activos ni toca
//! perfiles que estén compilando en ese momento.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Resumen de limpieza de artefactos de compilación Cargo en el ecosistema Cockpit Suite.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CargoPruneReport {
    pub workspaces_scanned: usize,
    pub entries_removed: usize,
}

/// Descubre los workspaces Rust del ecosistema (Cockpit + Agenda-Equipo/Cluster/Orbit/Tess/Kepler + Inertia).
pub(crate) fn discover_suite_workspaces(repo_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push_if_cargo = |dir: PathBuf| {
        if dir.join("Cargo.toml").is_file() && !out.iter().any(|p| p == &dir) {
            out.push(dir);
        }
    };
    push_if_cargo(repo_root.to_path_buf());
    let nested_ae = repo_root.join("Agenda-Equipo");
    push_if_cargo(nested_ae.clone());
    push_if_cargo(nested_ae.join("inertia"));
    if let Some(parent) = repo_root.parent() {
        let sib_ae = parent.join("Agenda-Equipo");
        push_if_cargo(sib_ae.clone());
        push_if_cargo(sib_ae.join("inertia"));
    }
    out
}

/// Poda automática segura en todos los workspaces de Cockpit Suite (invocada en arranque de Cockpit).
pub fn prune_suite_cargo_targets(repo_root: &Path, low_disk: bool) -> CargoPruneReport {
    let mut report = CargoPruneReport::default();
    let now = SystemTime::now();
    let active_grace = Duration::from_secs(if low_disk { 300 } else { 900 });
    let inc_max_age = Duration::from_secs(if low_disk { 2 * 3600 } else { 24 * 3600 });
    let deps_max_age = Duration::from_secs(if low_disk { 6 * 3600 } else { 3 * 86_400 });
    let ephem_max_age = Duration::from_secs(if low_disk { 4 * 3600 } else { 2 * 86_400 });
    let worktree_max_age = Duration::from_secs(if low_disk { 86_400 } else { 3 * 86_400 });

    for ws in discover_suite_workspaces(repo_root) {
        report.workspaces_scanned += 1;
        report.entries_removed += prune_workspace_target_at(
            &ws,
            now,
            active_grace,
            inc_max_age,
            deps_max_age,
            ephem_max_age,
            worktree_max_age,
        );
    }
    report
}

/// Limpia restos intermedios justo tras una compilación `--release` de Cockpit sin borrar los `.exe` finales.
pub fn prune_after_release_build(repo_root: &Path, low_disk: bool) -> usize {
    let release_dir = repo_root.join("target").join("release");
    if !release_dir.is_dir() {
        return 0;
    }
    let now = SystemTime::now();
    let mut removed = prune_stale_release_backups(&release_dir, now, Duration::from_secs(60));
    removed += prune_incremental_dir(&release_dir.join("incremental"), now, Duration::from_secs(0), 0);
    if low_disk {
        for sub in ["deps", "build", ".fingerprint", "examples"] {
            let p = release_dir.join(sub);
            if p.is_dir() && fs::remove_dir_all(&p).is_ok() {
                removed += 1;
            }
        }
    } else {
        removed += prune_old_files_in(&release_dir.join("deps"), now, Duration::from_secs(3600));
    }
    removed
}

pub(crate) fn prune_workspace_target_at(
    ws: &Path,
    now: SystemTime,
    active_grace: Duration,
    inc_max_age: Duration,
    deps_max_age: Duration,
    ephem_max_age: Duration,
    worktree_max_age: Duration,
) -> usize {
    let mut removed = 0usize;
    let target = ws.join("target");
    if target.is_dir() && !is_recently_active(&target.join(".cargo-lock"), now, active_grace) {
        for entry in fs::read_dir(&target).into_iter().flatten().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if is_ephemeral_profile(&name) {
                if !is_recently_active(&path, now, ephem_max_age) && fs::remove_dir_all(&path).is_ok() {
                    removed += 1;
                }
                continue;
            }
            if matches!(name.as_str(), "debug" | "release" | "release-fast") {
                if is_recently_active(&path, now, active_grace) {
                    continue;
                }
                removed += prune_stale_release_backups(&path, now, Duration::from_secs(60));
                removed += prune_incremental_dir(&path.join("incremental"), now, inc_max_age, 1);
                removed += prune_old_files_in(&path.join("deps"), now, deps_max_age);
            }
        }
    }
    removed += prune_stale_cockpit_staging(&ws.join(".cockpit"), now, worktree_max_age);
    removed
}

fn is_ephemeral_profile(name: &str) -> bool {
    name == "test-fast"
        || name == "creature-preview"
        || name.starts_with("qa-")
        || name.starts_with("stage")
        || name.starts_with("wasm32-")
}

fn is_recently_active(path: &Path, now: SystemTime, grace: Duration) -> bool {
    let Some(cutoff) = now.checked_sub(grace) else {
        return true;
    };
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .is_some_and(|t| t >= cutoff)
}

fn prune_stale_release_backups(profile_dir: &Path, now: SystemTime, min_age: Duration) -> usize {
    let cutoff = now.checked_sub(min_age);
    let mut removed = 0usize;
    for entry in fs::read_dir(profile_dir).into_iter().flatten().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_backup = lower.contains(".old.") || lower.ends_with(".bak") || lower.ends_with(".pdb");
        if is_backup
            && cutoff.is_some_and(|c| meta.modified().unwrap_or(UNIX_EPOCH) < c)
            && fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_incremental_dir(inc_dir: &Path, now: SystemTime, max_age: Duration, keep_per_crate: usize) -> usize {
    let Ok(rd) = fs::read_dir(inc_dir) else { return 0 };
    let cutoff = now.checked_sub(max_age);
    let mut groups: HashMap<String, Vec<(SystemTime, PathBuf)>> = HashMap::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let prefix = name.rsplit_once('-').map(|(k, _)| k).unwrap_or(&name).to_string();
        let mtime = entry.metadata().ok().and_then(|m| m.modified().ok()).unwrap_or(UNIX_EPOCH);
        groups.entry(prefix).or_default().push((mtime, path));
    }
    let mut removed = 0usize;
    for mut items in groups.into_values() {
        items.sort_by(|a, b| b.0.cmp(&a.0));
        for (idx, (mtime, path)) in items.into_iter().enumerate() {
            let expired = cutoff.is_some_and(|c| mtime < c);
            if (idx >= keep_per_crate || expired) && fs::remove_dir_all(path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn prune_old_files_in(dir: &Path, now: SystemTime, max_age: Duration) -> usize {
    let Some(cutoff) = now.checked_sub(max_age) else { return 0 };
    let mut removed = 0usize;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file()
            && meta.modified().is_ok_and(|t| t < cutoff)
            && fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

fn prune_stale_cockpit_staging(cockpit_dir: &Path, now: SystemTime, max_age: Duration) -> usize {
    let mut removed = 0usize;
    for entry in fs::read_dir(cockpit_dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let lower = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_staging = lower.starts_with("release-") || lower.starts_with("cluster-");
        if is_staging && !is_recently_active(&path, now, max_age) && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}
