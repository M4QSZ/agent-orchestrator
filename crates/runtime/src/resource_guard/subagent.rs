//! Control de admisión, ranuras de concurrencia y bloqueos exclusivos de puentes para subagentes.

use std::path::Path;

use crate::skills::app_data_dir;

use super::host_limits::{
    CRITICAL_RAM_FREE_GB, EXCLUSIVE_BRIDGES, current_ram_gb, host_limits_cached, round_1dp,
};
use super::metrics::{for_path, limits, persisted_snapshot, snapshot};

/// Devuelve los puentes exclusivos ordenados y deduplicados requeridos explícitamente en `allowed_bridges`.
pub fn exclusive_bridges_for_spec_with_mode(
    _read_only: bool,
    allowed_bridges: Option<&[String]>,
    _prompt: &str,
    _lean_mcp: bool,
) -> Vec<String> {
    let mut out = Vec::<String>::new();
    if let Some(list) = allowed_bridges {
        for raw in list {
            let norm = crate::bridges::normalize_bridge_id(raw);
            if EXCLUSIVE_BRIDGES.contains(&norm.as_str()) && !out.contains(&norm) {
                out.push(norm);
            }
        }
        out.sort();
    }
    out
}

/// Versión compatible sin parámetro `read_only`.
pub fn exclusive_bridges_for_spec(
    allowed_bridges: Option<&[String]>,
    prompt: &str,
    lean_mcp: bool,
) -> Vec<String> {
    exclusive_bridges_for_spec_with_mode(false, allowed_bridges, prompt, lean_mcp)
}

/// Determina si un subagente delegado ejecutará trabajo local pesado (GPU/3D/compilación).
/// Los exploradores `read_only` nunca consumen ranuras `max_parallel_heavy_3d`.
pub fn is_heavy_local_task_for_spec(
    read_only: bool,
    exclusive_bridges: &[String],
    prompt: &str,
) -> bool {
    if read_only {
        return false;
    }
    if exclusive_bridges
        .iter()
        .any(|b| b == "blender" || b == "unity-mcp")
    {
        return true;
    }
    let low = prompt.to_ascii_lowercase();
    [
        "blender.exe",
        "blender -b",
        "blender --background",
        "execute_blender_code",
        "cockpit_blender_audit",
        "rebuild in blender",
        "render in blender",
        "eevee",
        "cycles",
        "cargo build --release",
        "cargo test",
        "quadriflow",
        "remesh",
        "demucs",
        "openmm",
    ]
    .iter()
    .any(|k| low.contains(k))
}

/// Ayudante retrocompatible que asume tarea editable (`read_only == false`).
pub fn is_heavy_local_task(exclusive_bridges: &[String], prompt: &str) -> bool {
    is_heavy_local_task_for_spec(false, exclusive_bridges, prompt)
}

/// Permiso entre procesos para subagentes delegados con ranuras dinámicas y exclusión por puente.
pub struct SubagentPermit {
    _lock: std::fs::File,
    _heavy_lock: Option<std::fs::File>,
    _bridge_locks: Vec<BridgeLock>,
    pub warnings: Vec<String>,
}

/// Resultado de intentar admitir un nuevo subagente delegado.
pub enum SubagentAdmitOutcome {
    Granted(SubagentPermit),
    Busy { reason: String },
    CriticalRamBlocked { ram_free_gb: f64 },
}

fn try_lock_slot_in(dir: &Path, prefix: &str, max_slots: usize) -> Option<std::fs::File> {
    std::fs::create_dir_all(dir).ok()?;
    for slot in 0..max_slots.max(1) {
        let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(format!("{prefix}-{slot}.lock")))
        else {
            continue;
        };
        if file.try_lock().is_ok() {
            return Some(file);
        }
    }
    None
}

// Un proceso creado en paralelo puede conservar el descriptor hasta exec.
// Desbloquear explícitamente al terminar, incluso tras una adquisición parcial.
#[derive(Debug)]
pub(super) struct BridgeLock(std::fs::File);

impl Drop for BridgeLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(super) fn try_lock_exclusive_bridges_in(
    dir: &Path,
    bridges: &[String],
) -> Result<Vec<BridgeLock>, String> {
    if bridges.is_empty() {
        return Ok(Vec::new());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut locks = Vec::with_capacity(bridges.len());
    for bridge in bridges {
        let safe: String = bridge
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(format!("{safe}.lock")))
            .map_err(|e| e.to_string())?;
        if file.try_lock().is_err() {
            return Err(bridge.clone());
        }
        locks.push(BridgeLock(file));
    }
    Ok(locks)
}

#[cfg(all(test, unix))]
#[test]
fn bridge_unlock_does_not_wait_for_inherited_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let bridges = ["test".into()];
    let held = try_lock_exclusive_bridges_in(dir.path(), &bridges).unwrap();
    let inherited = held[0].0.try_clone().unwrap();
    drop(held);
    let _next = try_lock_exclusive_bridges_in(dir.path(), &bridges).unwrap();
    drop(inherited);
}

/// Evalúa RAM, puentes exclusivos y ranuras disponibles antes de conceder permiso a un subagente.
pub fn try_subagent_permit_scoped(
    cwd: &Path,
    exclusive_bridges: &[String],
    heavy_local: bool,
) -> SubagentAdmitOutcome {
    let host = host_limits_cached();
    let (live_free_gb, _) = current_ram_gb();
    let now_ts = chrono::Utc::now().timestamp();
    let mem_snap = snapshot();
    let base_snap = if mem_snap.sampled_at > 0 && now_ts - mem_snap.sampled_at <= 25 {
        mem_snap
    } else {
        persisted_snapshot()
    };
    let res = for_path(base_snap, cwd);
    let lim = limits();
    let fresh = res.sampled_at > 0 && now_ts - res.sampled_at <= 25;
    let effective_free_gb = if live_free_gb > 0.0 {
        live_free_gb
    } else if fresh {
        res.ram_free_gb
    } else {
        host.ram_free_gb
    };
    let mut warnings = Vec::new();
    let low_ram = effective_free_gb > 0.0 && effective_free_gb < CRITICAL_RAM_FREE_GB;
    if low_ram {
        if heavy_local {
            return SubagentAdmitOutcome::CriticalRamBlocked {
                ram_free_gb: round_1dp(effective_free_gb),
            };
        }
        warnings.push(format!(
            "[Aviso RAM baja: {:.1} GB libres < {:.1} GB — concurrencia limitada a 1; subagentes pesados bloqueados]",
            round_1dp(effective_free_gb),
            CRITICAL_RAM_FREE_GB
        ));
    }
    if fresh && (res.ram_used_pct >= lim.ram_pct || res.ram_free_gb < 0.75) {
        return SubagentAdmitOutcome::Busy {
            reason: format!("RAM crítica ({:.1} GB libres)", res.ram_free_gb),
        };
    }

    if heavy_local && res.heavy_blocked(&lim) {
        return SubagentAdmitOutcome::Busy { reason: res.label() };
    }
    let bridge_dir = app_data_dir().join("bridge_locks");
    let bridge_locks = match try_lock_exclusive_bridges_in(&bridge_dir, exclusive_bridges) {
        Ok(locks) => locks,
        Err(busy_bridge) => {
            return SubagentAdmitOutcome::Busy {
                reason: format!("bridge exclusivo `{busy_bridge}` ocupado por otro subagente"),
            };
        }
    };

    let heavy_lock = if heavy_local {
        let heavy_dir = app_data_dir().join("heavy_3d_slots");
        match try_lock_slot_in(&heavy_dir, "heavy3d", host.max_parallel_heavy_3d) {
            Some(f) => Some(f),
            None => {
                return SubagentAdmitOutcome::Busy {
                    reason: format!(
                        "límite host_limits.max_parallel_heavy_3d={} alcanzado",
                        host.max_parallel_heavy_3d
                    ),
                };
            }
        }
    } else {
        None
    };

    let max_text_slots = if low_ram || (fresh && res.cpu_pct >= lim.cpu_pct) {
        1
    } else if fresh {
        host.max_parallel_text.min(res.build_slots(host.cpu_cores))
    } else {
        host.max_parallel_text
    };
    let slot_dir = app_data_dir().join("subagent_slots");
    let Some(slot_lock) = try_lock_slot_in(&slot_dir, "slot", max_text_slots) else {
        return SubagentAdmitOutcome::Busy {
            reason: format!("límite de subagentes paralelos ({max_text_slots}) alcanzado"),
        };
    };

    SubagentAdmitOutcome::Granted(SubagentPermit {
        _lock: slot_lock,
        _heavy_lock: heavy_lock,
        _bridge_locks: bridge_locks,
        warnings,
    })
}

/// Versión simplificada para adquirir una ranura de subagente de texto sin puentes exclusivos.
pub fn try_subagent_permit(cwd: &Path) -> Option<SubagentPermit> {
    match try_subagent_permit_scoped(cwd, &[], false) {
        SubagentAdmitOutcome::Granted(p) => Some(p),
        _ => None,
    }
}
