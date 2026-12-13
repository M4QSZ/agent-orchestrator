//! Buzón inter-hilo (`peer_inbox/*.jsonl`) y acuses de lectura para notas de "Guiar" (`steer`).

use std::io::Write;
use std::path::PathBuf;

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::leases::fnv1a_hex;
use super::{PeerMessage, SteerReceipt};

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
