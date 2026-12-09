//! Espejos locales de hilos replicados desde otros equipos y fusión no destructiva de turnos.

use std::path::Path;

use super::io::{
    atomic_write_bytes_inner, compact_state_for_disk, peer_mirrors_dir_in, safe_file_stem,
};
use super::types::{MergeReport, SavedThread, SavedTurn, SavedWorkspaceState};

/// Persiste una instantánea de los hilos replicados de un equipo par en `peer_mirrors/<peer_key>.json`.
pub fn save_peer_mirror_in(
    base: &Path,
    peer_key: &str,
    threads: &[SavedThread],
) -> Result<usize, String> {
    let mut state = SavedWorkspaceState {
        threads: threads.to_vec(),
        ..Default::default()
    };
    compact_state_for_disk(&mut state);
    let dir = peer_mirrors_dir_in(base);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.json", safe_file_stem(peer_key)));
    let bytes = serde_json::to_vec(&state.threads).map_err(|e| e.to_string())?;
    atomic_write_bytes_inner(&path, &bytes, true)?;
    Ok(state.threads.len())
}

/// Carga los hilos guardados en el espejo de un equipo par específico.
pub fn load_peer_mirror_in(base: &Path, peer_key: &str) -> Vec<SavedThread> {
    let path = peer_mirrors_dir_in(base).join(format!("{}.json", safe_file_stem(peer_key)));
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<SavedThread>>(&b).ok())
        .unwrap_or_default()
}

/// Carga todos los hilos almacenados en `peer_mirrors/*.json`.
pub fn load_all_peer_mirrors_in(base: &Path) -> Vec<SavedThread> {
    let dir = peer_mirrors_dir_in(base);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(bytes) = std::fs::read(&p)
                && let Ok(mut threads) = serde_json::from_slice::<Vec<SavedThread>>(&bytes)
            {
                out.append(&mut threads);
            }
        }
    }
    out
}

fn turn_fingerprint(t: &SavedTurn) -> String {
    if t.is_user {
        format!("U:{}", t.user_text.trim())
    } else {
        let md = t.markdown_text.trim();
        let prefix = &md[..md.len().min(160)];
        format!("A:{}:{}", md.len(), prefix)
    }
}

/// Fusiona a nivel de turno hilos entrantes (desde otro equipo o espejo) dentro de `local`
/// sin borrar ni truncar jamás los turnos locales existentes.
pub fn merge_workspace_threads(
    local: &mut Vec<SavedThread>,
    incoming: Vec<SavedThread>,
) -> MergeReport {
    let mut report = MergeReport::default();
    for inc in incoming {
        if inc.id.trim().is_empty() {
            continue;
        }
        if let Some(existing) = local.iter_mut().find(|t| t.id == inc.id) {
            if existing.permission_profile.is_none() && inc.permission_profile.is_some() {
                existing.permission_profile = inc.permission_profile;
            }
            for rule in &inc.pinned_rules {
                if !existing
                    .pinned_rules
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case(rule))
                {
                    existing.pinned_rules.push(rule.clone());
                }
            }
            // Completar slots de sesiones CLI vacíos sin sobrescribir los ya enlazados.
            for i in 0..4 {
                if existing.cli_sessions[i].is_none() && inc.cli_sessions[i].is_some() {
                    existing.cli_sessions[i] = inc.cli_sessions[i].clone();
                    existing.cli_synced_turns[i] = inc.cli_synced_turns[i];
                    existing.cli_epoch_start[i] = inc.cli_epoch_start[i];
                    existing.cli_epoch_lean[i] = inc.cli_epoch_lean[i];
                }
            }
            if inc.turns.len() > existing.turns.len() {
                let mut seen: std::collections::HashSet<String> =
                    existing.turns.iter().map(turn_fingerprint).collect();
                let mut added_here = 0usize;
                for turn in inc.turns {
                    let fp = turn_fingerprint(&turn);
                    if seen.insert(fp) {
                        existing.turns.push(turn);
                        added_here += 1;
                    }
                }
                if added_here > 0 {
                    report.updated_threads += 1;
                    report.added_turns += added_here;
                }
            }
        } else {
            report.added_threads += 1;
            report.added_turns += inc.turns.len();
            local.push(inc);
        }
    }
    report
}
