//! Buzón inter-hilo (`peer_inbox/*.jsonl`) y acuses de lectura para notas de "Guiar" (`steer`).

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::leases::fnv1a_hex;
use super::{PeerMessage, SteerReceipt, SubagentSteer};

fn safe_thread_key(thread_id: &str) -> String {
    thread_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn peer_inbox_path(thread_id: &str) -> PathBuf {
    app_data_dir()
        .join("peer_inbox")
        .join(format!("{}.jsonl", safe_thread_key(thread_id)))
}

fn steer_receipt_path(thread_id: &str) -> PathBuf {
    app_data_dir()
        .join("peer_inbox")
        .join(format!("{}.steer_seen.json", safe_thread_key(thread_id)))
}

fn message_id(now: i64, from: &str, to: &str, body: &str) -> String {
    format!("pm-{now}-{}", fnv1a_hex(&format!("{from}:{to}:{body}")))
}

impl PeerMessage {
    pub fn is_user_steer_for(&self, thread: &str) -> bool {
        self.from_thread == "user" && self.to_thread == thread && self.kind.eq_ignore_ascii_case("steer")
    }

    // Older inboxes stored a 2,000-character preview but hashed the full payload.
    // A shared prefix alone cannot identify two corrections from the same chat.
    pub fn restore_steer_body(&mut self, thread: &str, original: &str) -> bool {
        let original = original.trim();
        if self.is_user_steer_for(thread)
            && original.len() > self.body.len()
            && original.starts_with(&self.body)
            && self.id == message_id(self.created_at, "user", thread, original)
        {
            self.body = original.to_owned();
            true
        } else {
            false
        }
    }
}

/// Envía un mensaje JSONL al buzón del hilo destino `to_thread`.
pub fn send_peer_message(
    from_thread: &str,
    to_thread: &str,
    kind: &str,
    body: &str,
) -> Result<PeerMessage, String> {
    let to = to_thread.trim();
    if to.is_empty() {
        return Err("Missing target `to_thread`".into());
    }
    let body_trimmed = body.trim();
    if body_trimmed.is_empty() {
        return Err("Empty peer message `body`".into());
    }
    let now = chrono::Utc::now().timestamp();
    let msg = PeerMessage {
        id: message_id(now, from_thread, to, body_trimmed),
        from_thread: from_thread.to_string(),
        to_thread: to.to_string(),
        kind: if kind.trim().is_empty() {
            "note".into()
        } else {
            kind.trim().to_string()
        },
        // The inbox is also the delivery channel for live corrections, including file paths.
        body: if from_thread == "user" && kind.trim().eq_ignore_ascii_case("steer") {
            body_trimmed.to_owned()
        } else {
            body_trimmed.chars().take(2_000).collect()
        },
        created_at: now,
    };
    let path = peer_inbox_path(to);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut line = serde_json::to_string(&msg).map_err(|e| e.to_string())?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    f.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    Ok(msg)
}

/// Lee los mensajes pendientes para `thread_id`; si `consume` es `true`, vacía el buzón.
pub fn read_peer_messages(thread_id: &str, consume: bool) -> Vec<PeerMessage> {
    let path = peer_inbox_path(thread_id);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let msgs: Vec<PeerMessage> = raw
        .lines()
        .filter_map(|l| serde_json::from_str::<PeerMessage>(l).ok())
        .collect();
    if consume {
        let _ = std::fs::remove_file(&path);
    }
    msgs
}

/// Registra que el agente de `thread_id` recibió y leyó `count` notas pendientes de "Guiar".
pub fn mark_steer_seen(thread_id: &str, via: &str, count: usize) {
    let path = steer_receipt_path(thread_id);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let receipt = SteerReceipt {
        seen_at: chrono::Utc::now().timestamp(),
        via: via.chars().take(60).collect(),
        count,
    };
    if let Ok(bytes) = serde_json::to_vec(&receipt) {
        let _ = atomic_write_bytes(&path, &bytes);
    }
}

/// Extrae el último acuse de lectura para que la UI muestre "✓✓ Visto" en la burbuja de chat.
pub fn take_steer_receipt(thread_id: &str) -> Option<SteerReceipt> {
    let path = steer_receipt_path(thread_id);
    let raw = std::fs::read(&path).ok()?;
    let receipt = serde_json::from_slice::<SteerReceipt>(&raw).ok();
    let _ = std::fs::remove_file(&path);
    receipt
}

/// Clave de buzón dedicada para notas de "Guiar" dirigidas a un subagente por `run_id`.
pub fn subagent_steer_inbox_key(run_id: &str) -> String {
    format!("subagent:{}", run_id.trim())
}

fn subagent_steers_log_path(run_id: &str) -> PathBuf {
    app_data_dir()
        .join("peer_inbox")
        .join(format!("subagent_{}.steers.json", safe_thread_key(run_id.trim())))
}

/// Envía una corrección en vivo ("Guiar") a un subagente activo y la registra para la UI.
pub fn send_subagent_steer(run_id: &str, from: &str, body: &str) -> Result<SubagentSteer, String> {
    let rid = run_id.trim();
    if rid.is_empty() {
        return Err("Missing target `run_id`".into());
    }
    let body_trimmed = body.trim();
    if body_trimmed.is_empty() {
        return Err("Empty steer message".into());
    }
    let from_norm = if from.trim().eq_ignore_ascii_case("user") {
        "user"
    } else {
        "coordinator"
    };
    let inbox_key = subagent_steer_inbox_key(rid);
    let msg = send_peer_message(from_norm, &inbox_key, "steer", body_trimmed)?;
    let entry = SubagentSteer {
        id: msg.id,
        from: from_norm.to_string(),
        body: msg.body,
        sent_at: msg.created_at,
        seen_at: None,
        seen_via: None,
    };
    let log_path = subagent_steers_log_path(rid);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut history = read_subagent_steers(rid);
    history.push(entry.clone());
    if history.len() > 40 {
        let drop_n = history.len() - 40;
        history.drain(0..drop_n);
    }
    if let Ok(bytes) = serde_json::to_vec(&history) {
        let _ = atomic_write_bytes(&log_path, &bytes);
    }
    Ok(entry)
}

/// Lee el historial de notas "Guiar" enviadas a un subagente (con estado de lectura).
pub fn read_subagent_steers(run_id: &str) -> Vec<SubagentSteer> {
    let rid = run_id.trim();
    if rid.is_empty() {
        return Vec::new();
    }
    let path = subagent_steers_log_path(rid);
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    serde_json::from_slice::<Vec<SubagentSteer>>(&bytes).unwrap_or_default()
}

/// Marca como vistas todas las notas "Guiar" pendientes de un subagente.
pub fn mark_subagent_steers_seen(run_id: &str, via: &str) {
    let rid = run_id.trim();
    if rid.is_empty() {
        return;
    }
    let now = chrono::Utc::now().timestamp();
    let via_clipped: String = via.chars().take(60).collect();
    let log_path = subagent_steers_log_path(rid);
    let mut history = read_subagent_steers(rid);
    let mut newly_seen = 0usize;
    for entry in &mut history {
        if entry.seen_at.is_none() {
            entry.seen_at = Some(now);
            entry.seen_via = Some(via_clipped.clone());
            newly_seen += 1;
        }
    }
    if newly_seen > 0
        && let Ok(bytes) = serde_json::to_vec(&history)
    {
        if let Some(parent) = log_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = atomic_write_bytes(&log_path, &bytes);
    }
    mark_steer_seen(&subagent_steer_inbox_key(rid), &via_clipped, newly_seen.max(1));
}

/// Elimina los archivos de buzón y log de "Guiar" asociados a un subagente finalizado.
pub(super) fn remove_subagent_steers_in(app_dir: &Path, run_id: &str) {
    let rid = run_id.trim();
    if rid.is_empty() {
        return;
    }
    let inbox = app_dir.join("peer_inbox");
    let safe = safe_thread_key(rid);
    let key = safe_thread_key(&subagent_steer_inbox_key(rid));
    for name in [
        format!("subagent_{safe}.steers.json"),
        format!("{key}.jsonl"),
        format!("{key}.steer_seen.json"),
    ] {
        let _ = std::fs::remove_file(inbox.join(name));
    }
}

/// Purga archivos antiguos `subagent_*.{steers.json,jsonl,steer_seen.json}` en `peer_inbox/`.
pub(super) fn prune_stale_subagent_steers_in(app_dir: &Path, max_age_secs: u64) -> usize {
    let Some(cutoff) =
        std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(max_age_secs))
    else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in std::fs::read_dir(app_dir.join("peer_inbox"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with("subagent_") {
            continue;
        }
        if entry
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .is_some_and(|t| t < cutoff)
            && std::fs::remove_file(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}
