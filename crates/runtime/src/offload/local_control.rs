//! Control IPC local de chats (`dispatch`, `batch`, `steer`, `stop`) sin mezclar hilos no pedidos.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use orchestrator_core::{AgentId, PermissionProfile};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const LOCAL_DISPATCH_DIR: &str = "local_dispatch";
pub const MAX_LOCAL_BATCH_ITEMS: usize = 4;

/// Tipo de acción local sobre un chat real en la UI abierta de Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalChatAction {
    #[default]
    Dispatch,
    Steer,
    Stop,
}

/// Elemento individual de un lote local (`dispatch_local` con `batch`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalBatchItem {
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// Solicitud IPC local en disco para abrir, continuar, guiar o detener un chat real
/// en el Cockpit abierto de esta misma PC (incluso si el servidor remoto LAN está apagado).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDispatchRequest {
    pub id: AgentId,
    #[serde(default)]
    pub action: LocalChatAction,
    pub thread_id: AgentId,
    #[serde(default)]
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
    /// `true` para comandos de Modo Dive In iniciados localmente por el usuario (conserva acceso `pc_*`).
    #[serde(default)]
    pub dive_in: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_bot_thread: Option<AgentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_id: Option<String>,
    #[serde(default)]
    pub created_at_ms: u128,
}

pub fn local_dispatch_dir() -> PathBuf {
    app_data_dir().join(LOCAL_DISPATCH_DIR)
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn clean_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn write_local_request(req: &LocalDispatchRequest) -> Result<(), String> {
    let dir = local_dispatch_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    let path = dir.join(format!("{:016}-{}.json", req.created_at_ms, req.id));
    let bytes = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    atomic_write_bytes(&path, &bytes)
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
    dispatch_local_inner(
        prompt, project, thread_id, title, model, effort, profile, focus, false, None, None,
    )
}

/// Encola un comando de Modo Dive In originado localmente por el usuario (sin marcar el turno como remoto).
pub fn dispatch_local_dive_in(
    prompt: &str,
    project: Option<&str>,
    thread_id: Option<&str>,
    focus: bool,
) -> Result<Value, String> {
    dispatch_local_inner(
        prompt, project, thread_id, None, None, None, None, focus, true, None, None,
    )
}

/// Igual que [`dispatch_local`], etiquetando opcionalmente `owner_bot_thread` y `batch_id`
/// para que la mascota dueña reciba el reporte resumido al finalizar sin mezclar chats ajenos.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_local_with_owner(
    prompt: &str,
    project: Option<&str>,
    thread_id: Option<&str>,
    title: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    profile: Option<PermissionProfile>,
    focus: bool,
    owner_bot_thread: Option<AgentId>,
    batch_id: Option<String>,
) -> Result<Value, String> {
    dispatch_local_inner(
        prompt, project, thread_id, title, model, effort, profile, focus, false, owner_bot_thread, batch_id,
    )
}

#[allow(clippy::too_many_arguments)]
fn dispatch_local_inner(
    prompt: &str,
    project: Option<&str>,
    thread_id: Option<&str>,
    title: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
    profile: Option<PermissionProfile>,
    focus: bool,
    dive_in: bool,
    owner_bot_thread: Option<AgentId>,
    batch_id: Option<String>,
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
    let req = LocalDispatchRequest {
        id,
        action: LocalChatAction::Dispatch,
        thread_id: tid,
        prompt: clean_prompt.to_string(),
        project: clean_opt(project),
        title: clean_opt(title),
        model: clean_opt(model),
        effort: clean_opt(effort),
        profile: if dive_in { profile } else { profile.or(Some(PermissionProfile::AcceptEdits)) },
        focus,
        dive_in,
        owner_bot_thread,
        batch_id: batch_id.clone(),
        created_at_ms: now_ms(),
    };
    write_local_request(&req)?;
    Ok(json!({
        "ok": true,
        "local": true,
        "thread_id": tid.to_string(),
        "prompt_id": id.to_string(),
        "request_id": id.to_string(),
        "created_new_chat": created_new_chat,
        "project": req.project,
        "title": req.title,
        "focus": focus,
        "batch_id": batch_id,
        "note": "Encolado en la UI local de Cockpit; usa cockpit_offload(action:'digest') o action:'watch' para vigilar progreso.",
    }))
}

/// Encola hasta [`MAX_LOCAL_BATCH_ITEMS`] chats independientes bajo un mismo `batch_id`
/// (siempre `focus: false`) para trabajo en paralelo sin mezclar conversaciones.
pub fn dispatch_local_batch(
    items: &[LocalBatchItem],
    owner_bot_thread: Option<AgentId>,
    profile: Option<PermissionProfile>,
) -> Result<Value, String> {
    if items.is_empty() {
        return Err("`batch` cannot be empty for `dispatch_local`.".into());
    }
    if items.len() > MAX_LOCAL_BATCH_ITEMS {
        return Err(format!(
            "`batch` supports at most {MAX_LOCAL_BATCH_ITEMS} parallel chats per request (got {}).",
            items.len()
        ));
    }
    let batch_id = format!("batch-{}", AgentId::new());
    let mut dispatched = Vec::with_capacity(items.len());
    for item in items {
        let res = dispatch_local_with_owner(
            &item.prompt,
            item.project.as_deref(),
            item.thread_id.as_deref(),
            item.title.as_deref(),
            item.model.as_deref(),
            item.effort.as_deref(),
            profile,
            false,
            owner_bot_thread,
            Some(batch_id.clone()),
        )?;
        dispatched.push(res);
    }
    Ok(json!({
        "ok": true,
        "local": true,
        "batch_id": batch_id,
        "count": dispatched.len(),
        "dispatched": dispatched,
    }))
}

/// Envía una guía (`steer`) en caliente a un chat local existente sin reiniciar su sesión.
pub fn steer_local(
    thread_id: &str,
    prompt: &str,
    owner_bot_thread: Option<AgentId>,
) -> Result<Value, String> {
    let tid = AgentId::from_uuid_str(thread_id.trim())
        .ok_or_else(|| "Invalid or missing `thread_id` for `steer_local`.".to_string())?;
    let clean_prompt = prompt.trim();
    if clean_prompt.is_empty() {
        return Err("Missing `prompt` for `cockpit_offload(action:'steer_local')`.".into());
    }
    let id = AgentId::new();
    let req = LocalDispatchRequest {
        id,
        action: LocalChatAction::Steer,
        thread_id: tid,
        prompt: clean_prompt.to_string(),
        project: None,
        title: None,
        model: None,
        effort: None,
        profile: None,
        focus: false,
        dive_in: false,
        owner_bot_thread,
        batch_id: None,
        created_at_ms: now_ms(),
    };
    write_local_request(&req)?;
    Ok(json!({
        "ok": true,
        "local": true,
        "action": "steer_local",
        "thread_id": tid.to_string(),
        "request_id": id.to_string(),
    }))
}

/// Detiene y pausa la cola de un chat local en curso.
pub fn stop_local(
    thread_id: &str,
    owner_bot_thread: Option<AgentId>,
) -> Result<Value, String> {
    let tid = AgentId::from_uuid_str(thread_id.trim())
        .ok_or_else(|| "Invalid or missing `thread_id` for `stop_local`.".to_string())?;
    let id = AgentId::new();
    let req = LocalDispatchRequest {
        id,
        action: LocalChatAction::Stop,
        thread_id: tid,
        prompt: String::new(),
        project: None,
        title: None,
        model: None,
        effort: None,
        profile: None,
        focus: false,
        dive_in: false,
        owner_bot_thread,
        batch_id: None,
        created_at_ms: now_ms(),
    };
    write_local_request(&req)?;
    Ok(json!({
        "ok": true,
        "local": true,
        "action": "stop_local",
        "thread_id": tid.to_string(),
        "request_id": id.to_string(),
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
