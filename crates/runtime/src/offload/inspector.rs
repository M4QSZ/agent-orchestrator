//! Inspección compacta y seguimiento en vivo de chats locales y remotos para el Coordinador.

use serde_json::{Value, json};

use crate::remote_client;

use super::dispatch::truncate_snippet;
use super::parse_resources_ram_pct;

/// Vista compacta de los chats locales de Cockpit (`workspace_index.json` + sesiones activas)
/// para que el Coordinador monitoree avances sin leer archivos crudos completos.
pub fn inspect_local_chats(thread_filter: Option<&str>, max_turns: usize) -> Value {
    let active_sessions = crate::coordination::active_sessions();
    let active_ids: std::collections::HashSet<String> = active_sessions
        .iter()
        .map(|s| s.thread_id.clone())
        .collect();
    let max_turns = max_turns.clamp(1, 12);
    let filter_low = thread_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let ws = crate::workspace_state::load_workspace_state().unwrap_or_default();
    let mut chats: Vec<Value> = Vec::new();
    for th in ws.threads.iter().take(32) {
        if let Some(ref flt) = filter_low
            && !th.id.to_ascii_lowercase().contains(flt)
            && !th.title.to_ascii_lowercase().contains(flt)
        {
            continue;
        }
        let running =
            active_ids.contains(&th.id) || th.turns.last().is_some_and(|t| t.was_active);
        let tail_start = th.turns.len().saturating_sub(max_turns);
        let turns: Vec<Value> = th.turns[tail_start..]
            .iter()
            .map(|t| {
                let text = if t.is_user {
                    truncate_snippet(&t.user_text, 240)
                } else {
                    truncate_snippet(&t.markdown_text, 320)
                };
                json!({
                    "id": t.id,
                    "role": if t.is_user { "user" } else { "assistant" },
                    "model": t.model_label,
                    "text": text,
                    "error": t.error_text,
                    "modified_files": t.modified_files.iter().map(|f| &f.path).collect::<Vec<_>>(),
                })
            })
            .collect();
        chats.push(json!({
            "location": "local",
            "id": th.id,
            "title": th.title,
            "working_dir": th.working_dir,
            "model": th.last_model_label,
            "running": running,
            "queued": th.queued_prompts.len(),
            "turn_count": th.turns.len(),
            "recent_turns": turns,
        }));
    }
    json!(chats)
}

/// Inspección en vivo de chats y recursos de equipos remotos emparejados vía `/v1/state`.
pub fn inspect_remote_chats(
    peer_query: Option<&str>,
    thread_filter: Option<&str>,
    max_turns: usize,
) -> Result<Value, String> {
    let peers = remote_client::load_peers();
    if peers.is_empty() {
        return Ok(json!([]));
    }
    let max_turns = max_turns.clamp(1, 12);
    let filter_low = thread_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let q_low = peer_query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let mut out = Vec::new();
    for peer in peers {
        if let Some(ref q) = q_low
            && !peer.label.to_ascii_lowercase().contains(q)
            && !peer.id.to_ascii_lowercase().contains(q)
            && !peer.origin.to_ascii_lowercase().contains(q)
        {
            continue;
        }
        match remote_client::state(&peer) {
            Ok(state) => {
                let ram_pct = parse_resources_ram_pct(&state.resources);
                let threads: Vec<Value> = state
                    .threads
                    .iter()
                    .filter(|t| {
                        filter_low.as_ref().is_none_or(|flt| {
                            t.id.to_ascii_lowercase().contains(flt)
                                || t.title.to_ascii_lowercase().contains(flt)
                        })
                    })
                    .take(24)
                    .map(|t| {
                        let start = t.turns.len().saturating_sub(max_turns);
                        let recent: Vec<Value> = t.turns[start..]
                            .iter()
                            .map(|turn| {
                                json!({
                                    "role": if turn.user { "user" } else { "assistant" },
                                    "text": truncate_snippet(&turn.text, 320),
                                    "status": turn.status,
                                    "error": turn.error,
                                })
                            })
                            .collect();
                        json!({
                            "location": "remote",
                            "peer_label": peer.label,
                            "id": t.id,
                            "title": t.title,
                            "project": t.project,
                            "model": t.model,
                            "running": t.running,
                            "queued": t.queued,
                            "turn_count": t.turns.len(),
                            "recent_turns": recent,
                        })
                    })
                    .collect();
                out.push(json!({
                    "peer_id": peer.id,
                    "peer_label": peer.label,
                    "origin": peer.origin,
                    "trusted": peer.trusted,
                    "online": true,
                    "host": state.host,
                    "resources": state.resources,
                    "ram_pct": ram_pct,
                    "threads": threads,
                }));
            }
            Err(err) => {
                out.push(json!({
                    "peer_id": peer.id,
                    "peer_label": peer.label,
                    "origin": peer.origin,
                    "trusted": peer.trusted,
                    "online": false,
                    "error": err,
                    "threads": [],
                }));
            }
        }
    }
    Ok(json!(out))
}

/// Resumen ejecutivo `$0` de chats locales (estado, proyecto, archivos tocados y última línea),
/// excluyendo chats archivados, en papelera y bots por defecto para no mezclar conversaciones.
pub fn digest_local_chats(thread_ids: Option<&[String]>, include_bots: bool) -> Value {
    let active_sessions = crate::coordination::active_sessions();
    let active_ids: std::collections::HashSet<String> = active_sessions
        .iter()
        .map(|s| s.thread_id.clone())
        .collect();
    let wanted: Option<std::collections::HashSet<String>> = thread_ids
        .filter(|ids| !ids.is_empty())
        .map(|ids| ids.iter().map(|s| s.trim().to_ascii_lowercase()).collect());

    let ws = crate::workspace_state::load_workspace_state().unwrap_or_default();
    let mut items = Vec::new();
    for th in ws.threads.iter().take(48) {
        if th.archived || th.trashed_at.is_some() {
            continue;
        }
        if !include_bots && th.is_assistant_bot {
            continue;
        }
        if let Some(ref set) = wanted
            && !set.contains(&th.id.to_ascii_lowercase())
        {
            continue;
        }
        let running =
            active_ids.contains(&th.id) || th.turns.last().is_some_and(|t| t.was_active);
        let last_assistant = th.turns.iter().rev().find(|t| !t.is_user);
        let err = last_assistant.and_then(|t| t.error_text.as_deref());
        let status = if running {
            "running"
        } else if !th.queued_prompts.is_empty() {
            "queued"
        } else if err.is_some() {
            "error"
        } else if last_assistant.is_some() {
            "done"
        } else {
            "idle"
        };
        let summary = err
            .map(|e| truncate_snippet(e, 180))
            .or_else(|| {
                last_assistant.and_then(|t| {
                    t.markdown_text
                        .lines()
                        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', '`', ' ']))
                        .find(|l| !l.is_empty())
                        .map(|l| truncate_snippet(l, 180))
                })
            })
            .unwrap_or_default();
        let modified_files: Vec<&str> = last_assistant
            .map(|t| t.modified_files.iter().map(|f| f.path.as_str()).take(8).collect())
            .unwrap_or_default();
        items.push(json!({
            "id": th.id,
            "title": th.title,
            "working_dir": th.working_dir,
            "model": th.last_model_label,
            "status": status,
            "queued": th.queued_prompts.len(),
            "turn_count": th.turns.len(),
            "modified_files": modified_files,
            "error": err.map(|e| truncate_snippet(e, 180)),
            "summary": summary,
        }));
    }
    json!({
        "count": items.len(),
        "chats": items,
    })
}

/// Observa el progreso en vivo de un `thread_id` específico (busca en local primero si no se
/// especifica `peer_query`, y luego en equipos remotos).
pub fn watch_chat(
    thread_id: &str,
    peer_query: Option<&str>,
    max_turns: usize,
) -> Result<Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("Missing `thread_id` for `watch`.".into());
    }
    if peer_query.is_none() {
        let local = inspect_local_chats(Some(tid), max_turns);
        if let Some(first) = local.as_array().and_then(|arr| arr.first()) {
            return Ok(first.clone());
        }
    }
    let remote = inspect_remote_chats(peer_query, Some(tid), max_turns)?;
    if let Some(peers) = remote.as_array() {
        for p in peers {
            if let Some(first) = p
                .get("threads")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
            {
                return Ok(json!({
                    "peer_label": p["peer_label"],
                    "resources": p["resources"],
                    "chat": first,
                }));
            }
        }
    }
    Err(format!(
        "No se encontró el chat `{tid}` ni en local ni en equipos remotos."
    ))
}
