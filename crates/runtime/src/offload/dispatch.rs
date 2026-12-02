//! Selección de equipo remoto emparejado y despacho de prompts por `/v1/prompt`.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use orchestrator_core::{AgentId, PermissionProfile};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::remote_client::{self, Peer};
use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

use super::is_game_mode;

const LOCAL_DISPATCH_DIR: &str = "local_dispatch";

/// Solicitud IPC local en disco para que un agente/MCP abra o continúe un chat real
/// en el Cockpit abierto de esta misma PC (incluso si el servidor remoto LAN está apagado).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDispatchRequest {
    pub id: AgentId,
    pub thread_id: AgentId,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<PermissionProfile>,
    #[serde(default)]
    pub focus: bool,
    #[serde(default)]
    pub created_at_ms: u128,
}

pub fn local_dispatch_dir() -> PathBuf {
    app_data_dir().join(LOCAL_DISPATCH_DIR)
}

/// Encola un prompt para abrir un chat visible nuevo (o continuar `thread_id`) en la UI local de Cockpit.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_local(
    prompt: &str,
    project: Option<&str>,
    thread_id: Option<&str>,
    title: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    profile: Option<PermissionProfile>,
    focus: bool,
) -> Result<Value, String> {
    let clean_prompt = prompt.trim();
    if clean_prompt.is_empty() {
        return Err("Missing `prompt` for `cockpit_offload(action:'dispatch_local')`.".into());
    }
    let id = AgentId::new();
    let (tid, created_new_chat) = match thread_id.and_then(AgentId::from_uuid_str) {
        Some(existing) => (existing, false),
        None => (AgentId::new(), true),
    };
    let created_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let req = LocalDispatchRequest {
        id,
        thread_id: tid,
        prompt: clean_prompt.to_string(),
        project: project
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        title: title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        model: model
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        effort: effort
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        profile: profile.or(Some(PermissionProfile::AcceptEdits)),
        focus,
        created_at_ms,
    };
    let dir = local_dispatch_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    let path = dir.join(format!("{created_at_ms:016}-{id}.json"));
    let bytes = serde_json::to_vec(&req).map_err(|e| e.to_string())?;
    atomic_write_bytes(&path, &bytes)?;
    Ok(json!({
        "ok": true,
        "local": true,
        "thread_id": tid.to_string(),
        "prompt_id": id.to_string(),
        "created_new_chat": created_new_chat,
        "project": req.project,
        "title": req.title,
        "focus": req.focus,
        "note": "Encolado en la UI local de Cockpit; usa cockpit_offload(action:'watch', thread_id:...) para vigilar progreso.",
    }))
}

/// Drena hasta `max` solicitudes locales pendientes ordenadas cronológicamente y elimina los archivos ya leídos.
pub fn drain_local_dispatches(max: usize) -> Vec<LocalDispatchRequest> {
    let dir = local_dispatch_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files.into_iter().take(max.max(1)) {
        if let Ok(bytes) = std::fs::read(&path) {
            let _ = std::fs::remove_file(&path);
            if let Ok(req) = serde_json::from_slice::<LocalDispatchRequest>(&bytes) {
                out.push(req);
            }
        }
    }
    out
}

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
