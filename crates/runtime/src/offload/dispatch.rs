//! Selección de equipo remoto emparejado y despacho de prompts por `/v1/prompt`.

use orchestrator_core::{AgentId, PermissionProfile};
use serde_json::{Value, json};

use crate::remote_client::{self, Peer};

use super::is_game_mode;

/// Selecciona un equipo remoto por consulta opcional (`label`, `id` u `origin`),
/// o bien el primer equipo confiable disponible.
fn select_peer<'a>(peers: &'a [Peer], peer_query: Option<&str>) -> Result<&'a Peer, String> {
    if peers.is_empty() {
        return Err(
            "No hay equipos remotos emparejados en EQUIPOS (empareja otro equipo primero).".into(),
        );
    }
    if let Some(q) = peer_query.filter(|s| !s.trim().is_empty()) {
        let ql = q.trim().to_ascii_lowercase();
        peers
            .iter()
            .find(|p| {
                p.label.to_ascii_lowercase().contains(&ql)
                    || p.id.to_ascii_lowercase().contains(&ql)
                    || p.origin.to_ascii_lowercase().contains(&ql)
            })
            .ok_or_else(|| format!("No remote peer matching `{q}`."))
    } else {
        Ok(peers.iter().find(|p| p.trusted).unwrap_or(&peers[0]))
    }
}

/// Trunca un fragmento de texto a `max_chars` caracteres añadiendo puntos suspensivos si excede.
pub(super) fn truncate_snippet(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let head: String = trimmed.chars().take(max_chars).collect();
    format!("{head}…")
}

/// Envía `prompt` a un par remoto (chat nuevo o `thread_id` existente) devolviendo metadatos
/// estructurados para seguimiento posterior con [`super::watch_chat`].
pub fn dispatch_to_peer_ex(
    prompt: &str,
    peer_query: Option<&str>,
    project: Option<&str>,
    thread_id: Option<&str>,
    profile_override: Option<PermissionProfile>,
) -> Result<Value, String> {
    let peers = remote_client::load_peers();
    let peer = select_peer(&peers, peer_query)?;
    let (tid, created_new_chat) = match thread_id.and_then(AgentId::from_uuid_str) {
        Some(existing) => (existing, false),
        None => (AgentId::new(), true),
    };
    let profile = profile_override
        .or(Some(PermissionProfile::AcceptEdits))
        .filter(|_| peer.trusted);
    let msg_id = remote_client::send_prompt(peer, tid, prompt, project, profile)?;
    Ok(json!({
        "ok": true,
        "peer_id": peer.id,
        "peer_label": peer.label,
        "peer_origin": peer.origin,
        "trusted": peer.trusted,
        "thread_id": tid.to_string(),
        "prompt_id": msg_id.to_string(),
        "created_new_chat": created_new_chat,
        "game_mode": is_game_mode(),
    }))
}

/// Envía `prompt` a un equipo remoto emparejado y devuelve un resumen legible en una línea.
pub fn dispatch_to_peer(
    prompt: &str,
    peer_query: Option<&str>,
    project: Option<&str>,
) -> Result<String, String> {
    let val = dispatch_to_peer_ex(prompt, peer_query, project, None, None)?;
    Ok(format!(
        "Offload enviado a `{}` ({}) · thread={} · prompt_id={}",
        val["peer_label"].as_str().unwrap_or("Equipo"),
        val["peer_origin"].as_str().unwrap_or(""),
        val["thread_id"].as_str().unwrap_or(""),
        val["prompt_id"].as_str().unwrap_or(""),
    ))
}
