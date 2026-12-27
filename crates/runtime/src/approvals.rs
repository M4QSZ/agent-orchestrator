//! Cola interactiva de aprobación por comando (PC de escritorio + móvil Wi-Fi/4G).
//!
//! Usa persistencia atómica en `app_data_dir()/pending_approvals.json` para que tanto
//! subprocesos de hooks (`orchestrator-ui --claude-hook`), herramientas MCP, la UI de
//! escritorio y el servidor remoto (`/v1/approvals` + `/v1/approvals/decide`) compartan
//! decisiones en tiempo real sin puertos adicionales.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use orchestrator_core::AgentId;
use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

mod risk;
mod store;
#[cfg(test)]
mod tests;

pub use risk::{classify_command_risk, command_session_prefix, is_session_allowed_in};
use risk::cacheable_prefixes;
use store::{
    load_permanent_store_in,
    load_store_in,
    save_permanent_store_in,
    save_store_in,
    with_store_lock,
};

const MAX_SESSION_PREFIXES: usize = 64;
const MAX_PERMANENT_PREFIXES: usize = 512;
/// Tras N aprobaciones "Permitir una vez" del mismo prefijo, se auto-promueve a sesión.
const AUTO_LEARN_THRESHOLD: u32 = 2;
/// Ventana en la que una decisión idéntica reciente se reutiliza (reintentos / workers paralelos).
const RECENT_DECISION_REUSE_MS: i64 = 20_000;

/// Nivel de riesgo determinista estimado para un comando de shell/herramienta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandRisk {
    Safe,
    Moderate,
    High,
}

impl CommandRisk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "BAJO",
            Self::Moderate => "MEDIO",
            Self::High => "ALTO",
        }
    }
}

/// Decisión tomada por el usuario desde PC o móvil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    AllowOnce,
    AllowSession,
    AllowForever,
    AllowAllForever,
    Deny,
}

impl ApprovalDecision {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" | "allow_once" | "once" | "approve" => Some(Self::AllowOnce),
            "allow_session" | "session" => Some(Self::AllowSession),
            "allow_forever" | "forever" | "always" | "permanent" => Some(Self::AllowForever),
            "allow_all_forever" | "allow_all" | "always_all" => Some(Self::AllowAllForever),
            "deny" | "reject" | "block" => Some(Self::Deny),
            _ => None,
        }
    }

    pub fn is_allowed(self) -> bool {
        matches!(
            self,
            Self::AllowOnce | Self::AllowSession | Self::AllowForever | Self::AllowAllForever
        )
    }
}

/// Solicitud interactiva de aprobación de comando.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingApproval {
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub engine: String,
    pub risk: CommandRisk,
    pub reason: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<ApprovalDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ApprovalStore {
    #[serde(default)]
    items: Vec<PendingApproval>,
    #[serde(default)]
    session_allow_prefixes: Vec<String>,
    /// Contador de "Permitir una vez" por prefijo (auto-aprendizaje de sesión).
    #[serde(default)]
    once_counts: Vec<(String, u32)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PermanentApprovalStore {
    #[serde(default)]
    allow_all_forever: bool,
    #[serde(default)]
    forever_allow_prefixes: Vec<String>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Lista aprobaciones pendientes (sin decidir y no caducadas) en un directorio dado.
pub fn list_pending_in(dir: &Path) -> Vec<PendingApproval> {
    let now = now_ms();
    load_store_in(dir)
        .items
        .into_iter()
        .filter(|it| it.decision.is_none() && it.expires_at_ms > now)
        .collect()
}

/// Lista aprobaciones pendientes del usuario actual.
pub fn list_pending_approvals() -> Vec<PendingApproval> {
    list_pending_in(&app_data_dir())
}

/// Activa o desactiva la aprobación permanente global (conceder 1 vez para siempre).
pub fn set_allow_all_forever_in(dir: &Path, allow_all: bool) -> Result<(), String> {
    with_store_lock(dir, || {
        let mut perm = load_permanent_store_in(dir);
        perm.allow_all_forever = allow_all;
        save_permanent_store_in(dir, &mut perm)
    })
}

/// Activa o desactiva la aprobación permanente global en `app_data_dir()`.
pub fn set_allow_all_forever(allow_all: bool) -> Result<(), String> {
    set_allow_all_forever_in(&app_data_dir(), allow_all)
}

/// Devuelve `(allow_all_forever, num_forever_prefixes)` en el directorio dado.
pub fn permanent_approvals_summary_in(dir: &Path) -> (bool, usize) {
    let perm = load_permanent_store_in(dir);
    (perm.allow_all_forever, perm.forever_allow_prefixes.len())
}

/// Devuelve `(allow_all_forever, num_forever_prefixes)` en `app_data_dir()`.
pub fn permanent_approvals_summary() -> (bool, usize) {
    permanent_approvals_summary_in(&app_data_dir())
}

/// Limpia todas las aprobaciones permanentes (`allow_all_forever` y prefijos guardados) y de sesión.
pub fn clear_all_approvals_in(dir: &Path) -> Result<(), String> {
    with_store_lock(dir, || {
        let mut perm = PermanentApprovalStore::default();
        save_permanent_store_in(dir, &mut perm)?;
        let mut store = load_store_in(dir);
        store.session_allow_prefixes.clear();
        let _ = save_store_in(dir, &mut store);
        Ok(())
    })
}

/// Limpia todas las aprobaciones permanentes y de sesión en `app_data_dir()`.
pub fn clear_all_approvals() -> Result<(), String> {
    clear_all_approvals_in(&app_data_dir())
}

/// Limpia la lista de prefijos autorizados en la sesión.
pub fn clear_session_allowlist_in(dir: &Path) {
    with_store_lock(dir, || {
        let mut store = load_store_in(dir);
        store.session_allow_prefixes.clear();
        let _ = save_store_in(dir, &mut store);
    });
}

/// Registra una nueva solicitud de aprobación pendiente y la devuelve.
pub fn submit_approval_in(
    dir: &Path,
    command: &str,
    working_dir: &str,
    engine: &str,
    ttl: Duration,
) -> Result<PendingApproval, String> {
    with_store_lock(dir, || {
        let (risk, reason) = classify_command_risk(command);
        let now = now_ms();
        let item = PendingApproval {
            id: AgentId::new().to_string(),
            command: command.trim().chars().take(1_200).collect(),
            working_dir: working_dir.trim().chars().take(400).collect(),
            engine: engine.trim().chars().take(48).collect(),
            risk,
            reason: reason.to_string(),
            created_at_ms: now,
            expires_at_ms: now + ttl.as_millis() as i64,
            decision: None,
            decided_by: None,
        };
        let mut store = load_store_in(dir);
        store.items.push(item.clone());
        save_store_in(dir, &mut store)?;
        Ok(item)
    })
}

/// Resuelve una aprobación pendiente por ID (desde PC de escritorio o móvil 4G).
pub fn decide_approval_in(
    dir: &Path,
    id: &str,
    decision: ApprovalDecision,
    decided_by: &str,
) -> Result<PendingApproval, String> {
    with_store_lock(dir, || {
        let mut store = load_store_in(dir);
        let Some(item) = store.items.iter_mut().find(|it| it.id == id) else {
            return Err("Solicitud de aprobación no encontrada o caducada.".into());
        };
        item.decision = Some(decision);
        item.decided_by = Some(decided_by.chars().take(60).collect());
        let updated = item.clone();
        let prefixes = cacheable_prefixes(&updated.command, updated.risk);
        if matches!(decision, ApprovalDecision::AllowSession | ApprovalDecision::AllowForever) {
            for pref in &prefixes {
                if !store.session_allow_prefixes.contains(pref) {
                    store.session_allow_prefixes.push(pref.clone());
                }
            }
            if decision == ApprovalDecision::AllowForever && !prefixes.is_empty() {
                let mut perm = load_permanent_store_in(dir);
                for pref in prefixes {
                    if !perm.forever_allow_prefixes.contains(&pref) {
                        perm.forever_allow_prefixes.push(pref);
                    }
                }
                let _ = save_permanent_store_in(dir, &mut perm);
            }
        } else if decision == ApprovalDecision::AllowOnce {
            // Auto-aprendizaje: el mismo prefijo aprobado N veces pasa a sesión.
            for pref in prefixes {
                let count = match store.once_counts.iter_mut().find(|(p, _)| *p == pref) {
                    Some((_, n)) => {
                        *n += 1;
                        *n
                    }
                    None => {
                        store.once_counts.push((pref.clone(), 1));
                        1
                    }
                };
                if count >= AUTO_LEARN_THRESHOLD && !store.session_allow_prefixes.contains(&pref) {
                    store.session_allow_prefixes.push(pref);
                }
            }
            if store.once_counts.len() > MAX_SESSION_PREFIXES {
                let drop_n = store.once_counts.len() - MAX_SESSION_PREFIXES;
                store.once_counts.drain(0..drop_n);
            }
        } else if decision == ApprovalDecision::AllowAllForever {
            let mut perm = load_permanent_store_in(dir);
            perm.allow_all_forever = true;
            let _ = save_permanent_store_in(dir, &mut perm);
            // Auto-approve any other currently pending items in the queue too.
            for other in &mut store.items {
                if other.decision.is_none() {
                    other.decision = Some(ApprovalDecision::AllowAllForever);
                    other.decided_by = updated.decided_by.clone();
                }
            }
        }
        save_store_in(dir, &mut store)?;
        Ok(updated)
    })
}

/// Resuelve una aprobación pendiente en `app_data_dir()`.
pub fn decide_approval(
    id: &str,
    decision: ApprovalDecision,
    decided_by: &str,
) -> Result<PendingApproval, String> {
    decide_approval_in(&app_data_dir(), id, decision, decided_by)
}

/// Envía una solicitud interactiva y espera bloqueo seguro hasta recibir decisión o vencer `timeout`.
/// Si vence el tiempo sin respuesta, falla de forma segura devolviendo `ApprovalDecision::Deny`.
pub fn request_and_wait_approval_in(
    dir: &Path,
    command: &str,
    working_dir: &str,
    engine: &str,
    timeout: Duration,
) -> ApprovalDecision {
    if is_session_allowed_in(dir, command) {
        return ApprovalDecision::AllowSession;
    }
    // Dedup atómico (sin TOCTOU): workers paralelos / reintentos del mismo comando
    // comparten 1 solo banner, y una decisión reciente (<20 s) se reutiliza sin preguntar.
    let cmd_key: String = command.trim().chars().take(1_200).collect();
    let wd_key: String = working_dir.trim().chars().take(400).collect();
    let req = with_store_lock(dir, || -> Result<PendingApproval, String> {
        let now = now_ms();
        let mut store = load_store_in(dir);
        if let Some(existing) = store.items.iter().rev().find(|it| {
            it.command == cmd_key
                && it.working_dir == wd_key
                && match it.decision {
                    None => it.expires_at_ms > now,
                    // Reusar también un "Denegar" humano reciente (no los timeouts).
                    Some(d) => {
                        now - it.created_at_ms < RECENT_DECISION_REUSE_MS
                            && if d.is_allowed() {
                                it.risk != CommandRisk::High
                            } else {
                                it.decided_by.as_deref() != Some("timeout")
                            }
                    }
                }
        }) {
            return Ok(existing.clone());
        }
        let (risk, reason) = classify_command_risk(command);
        let item = PendingApproval {
            id: AgentId::new().to_string(),
            command: cmd_key,
            working_dir: wd_key,
            engine: engine.trim().chars().take(48).collect(),
            risk,
            reason: reason.to_string(),
            created_at_ms: now,
            expires_at_ms: now + timeout.as_millis() as i64,
            decision: None,
            decided_by: None,
        };
        store.items.push(item.clone());
        save_store_in(dir, &mut store)?;
        Ok(item)
    });
    let Ok(req) = req else {
        return ApprovalDecision::Deny;
    };
    if let Some(dec) = req.decision {
        return dec;
    }
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(120));
        let store = load_store_in(dir);
        if let Some(found) = store.items.iter().find(|it| it.id == req.id)
            && let Some(dec) = found.decision
        {
            return dec;
        }
    }
    // Marca como denegada por timeout para limpiar banners en PC/móvil.
    let _ = decide_approval_in(dir, &req.id, ApprovalDecision::Deny, "timeout");
    ApprovalDecision::Deny
}

/// Igual que `request_and_wait_approval_in` usando `app_data_dir()`.
pub fn request_and_wait_approval(
    command: &str,
    working_dir: &str,
    engine: &str,
    timeout: Duration,
) -> ApprovalDecision {
    request_and_wait_approval_in(&app_data_dir(), command, working_dir, engine, timeout)
}
