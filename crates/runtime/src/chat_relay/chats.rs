//! Lectura, resolución fuzzy segura y envío cross-chat sin Bash sobre `workspace.db` / `sessions/*.jsonl`.

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::workspace_state::{SavedThread, SavedTurn, load_workspace_state_in};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatSummary {
    pub thread_id: String,
    pub title: String,
    pub project: String,
    pub working_dir: String,
    pub engine: String,
    pub model: String,
    pub status: String,
    pub last_turn_id: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessageView {
    pub turn_id: String,
    pub role: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatReadResult {
    pub thread_id: String,
    pub title: String,
    pub status: String,
    pub last_turn_id: Option<String>,
    pub last_error: Option<String>,
    pub messages: Vec<ChatMessageView>,
}

fn project_name_from_dir(dir: &str) -> String {
    Path::new(dir)
        .file_name()
        .and_then(|s| s.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| dir.to_string())
}

pub fn infer_thread_status(thread: &SavedThread) -> &'static str {
    if let Some(last) = thread.turns.last() {
        if last.was_active {
            return "running";
        }
        if let Some(err) = last.error_text.as_deref() {
            let low = err.to_ascii_lowercase();
            if low.contains("approval") || low.contains("sin permiso") || low.contains("auto-denied") {
                return "awaiting_approval";
            }
            return "error";
        }
    }
    if !thread.queued_prompts.is_empty() {
        return "queued";
    }
    "idle"
}

fn thread_updated_at(base_dir: &Path, thread_id: &str) -> i64 {
    let session_path = crate::workspace_state::sessions_dir_in(base_dir)
        .join(format!("{thread_id}.jsonl"));
    let meta_time = std::fs::metadata(&session_path)
        .or_else(|_| std::fs::metadata(crate::workspace_state::workspace_db_path_in(base_dir)))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    meta_time.unwrap_or(0)
}

pub fn last_assistant_turn(thread: &SavedThread) -> Option<&SavedTurn> {
    thread.turns.iter().rev().find(|t| !t.is_user)
}

// Read a consistent snapshot without loading turns belonging to other conversations.
fn sqlite_threads_in(base_dir: &Path, wanted: Option<&str>) -> Option<Vec<SavedThread>> {
    use rusqlite::{Connection, OpenFlags, params};
    let path = crate::workspace_state::workspace_db_path_in(base_dir);
    if !path.is_file() {
        return None;
    }
    let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    conn.busy_timeout(Duration::from_secs(3)).ok()?;
    let tx = conn.transaction().ok()?;
    let has_state: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_meta WHERE key = 'state')",
        [],
        |row| row.get(0),
    ).ok()?;
    if !has_state {
        return None;
    }
    let mut threads = Vec::new();
    {
        let has_threads: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM threads)", [], |r| r.get(0)).ok()?;
        if !has_threads {
            return None;
        }
        let mut stmt = tx.prepare("SELECT id, meta_json, turn_count FROM threads WHERE (?1 IS NULL OR id = ?1) ORDER BY ord ASC").ok()?;
        let mut rows = stmt.query(params![wanted]).ok()?;
        while let Some(row) = rows.next().ok()? {
            let id: String = row.get(0).ok()?;
            let meta: String = row.get(1).ok()?;
            let expected = row.get::<_, i64>(2).ok()?.max(0) as usize;
            let mut thread: SavedThread = serde_json::from_str(&meta).ok()?;
            let count: i64 = tx.query_row("SELECT COUNT(*) FROM turns WHERE thread_id = ?1", params![id], |r| r.get(0)).ok()?;
            if (count as usize) < expected {
                return None;
            }
            let sql = if wanted.is_some() {
                "SELECT turn_json FROM turns WHERE thread_id = ?1 ORDER BY seq ASC"
            } else {
                "SELECT turn_json FROM turns WHERE thread_id = ?1 ORDER BY seq DESC LIMIT 1"
            };
            let mut turns = tx.prepare(sql).ok()?;
            let mut rows = turns.query(params![id]).ok()?;
            if expected > 0 {
                thread.turns.clear();
            }
            while let Some(row) = rows.next().ok()? {
                let raw: String = row.get(0).ok()?;
                thread.turns.push(serde_json::from_str(&raw).ok()?);
            }
            threads.push(thread);
        }
    }
    Some(threads)
}

pub fn list_chats_in(
    base_dir: &Path,
    query: Option<&str>,
    project: Option<&str>,
    status: Option<&str>,
    limit: usize,
) -> Vec<ChatSummary> {
    let threads = sqlite_threads_in(base_dir, None).or_else(|| load_workspace_state_in(base_dir).map(|state| state.threads)).unwrap_or_default();
    let q_lc = query.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let proj_lc = project.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let stat_lc = status.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());

    let mut out = Vec::new();
    for th in &threads {
        if th.trashed_at.is_some() || th.archived {
            continue;
        }
        let proj = project_name_from_dir(&th.working_dir);
        let st = infer_thread_status(th);
        if let Some(ref q) = q_lc
            && !th.title.to_ascii_lowercase().contains(q)
            && !th.id.to_ascii_lowercase().contains(q)
        {
            continue;
        }
        if let Some(ref p) = proj_lc
            && !proj.to_ascii_lowercase().contains(p)
            && !th.working_dir.to_ascii_lowercase().contains(p)
        {
            continue;
        }
        if let Some(ref s) = stat_lc && st != s {
            continue;
        }
        let model = th
            .model_selection
            .as_ref()
            .map(|m| m.id.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| th.last_model_label.clone());
        out.push(ChatSummary {
            thread_id: th.id.clone(),
            title: th.title.clone(),
            project: proj,
            working_dir: th.working_dir.clone(),
            engine: format!("{:?}", th.last_kind).to_ascii_lowercase(),
            model,
            status: st.to_string(),
            last_turn_id: th.turns.last().map(|t| t.id.to_string()),
            updated_at: thread_updated_at(base_dir, &th.id),
        });
        if out.len() >= limit.clamp(1, 200) {
            break;
        }
    }
    out
}

pub fn read_chat_in(
    base_dir: &Path,
    thread_id: &str,
    last_n: usize,
    role: &str,
    max_chars: usize,
) -> Result<ChatReadResult, String> {
    let wanted = thread_id.trim();
    let threads = sqlite_threads_in(base_dir, Some(wanted))
        .or_else(|| load_workspace_state_in(base_dir).map(|state| state.threads))
        .ok_or_else(|| "No hay estado de workspace persistido en disco.".to_string())?;
    let th = threads
        .iter()
        .find(|t| t.id == wanted && t.trashed_at.is_none())
        .ok_or_else(|| format!("Thread `{wanted}` no encontrado."))?;

    let status = infer_thread_status(th).to_string();
    let last_turn_id = th.turns.last().map(|t| t.id.to_string());
    let last_error = th
        .turns
        .iter()
        .rev()
        .find_map(|t| t.error_text.as_deref())
        .map(ToOwned::to_owned);

    let want_all = role.eq_ignore_ascii_case("all");
    let take_n = last_n.clamp(1, 50);
    let filtered: Vec<&SavedTurn> = th
        .turns
        .iter()
        .filter(|t| want_all || !t.is_user)
        .collect();
    let start = filtered.len().saturating_sub(take_n);
    let budget = max_chars.clamp(200, 64_000);
    let mut remaining = budget;
    let mut messages = Vec::new();
    for turn in &filtered[start..] {
        let raw = if turn.is_user {
            turn.user_text.as_str()
        } else {
            turn.markdown_text.as_str()
        };
        let clipped: String = if raw.chars().count() > remaining {
            let mut s: String = raw.chars().take(remaining).collect();
            s.push('…');
            remaining = 0;
            s
        } else {
            remaining = remaining.saturating_sub(raw.chars().count());
            raw.to_string()
        };
        messages.push(ChatMessageView {
            turn_id: turn.id.to_string(),
            role: if turn.is_user { "user".into() } else { "assistant".into() },
            text: clipped,
            error: turn.error_text.clone(),
        });
    }

    Ok(ChatReadResult {
        thread_id: th.id.clone(),
        title: th.title.clone(),
        status,
        last_turn_id,
        last_error,
        messages,
    })
}

/// Resuelve un hilo por UUID exacto o por título (exacto case-insensitive primero, luego substring).
/// Si el título coincide con más de un hilo, devuelve error listando todos los candidatos.
pub fn resolve_thread_in(
    base_dir: &Path,
    thread_id: Option<&str>,
    title: Option<&str>,
) -> Result<ChatSummary, String> {
    let all = list_chats_in(base_dir, None, None, None, 200);
    if let Some(tid) = thread_id.map(str::trim).filter(|s| !s.is_empty()) {
        return all
            .into_iter()
            .find(|c| c.thread_id == tid)
            .ok_or_else(|| format!("No existe un chat activo con thread_id `{tid}`."));
    }
    let Some(raw_title) = title.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err("Debes indicar `thread_id` o `title`.".into());
    };
    let needle = raw_title.to_ascii_lowercase();
    let exact: Vec<&ChatSummary> = all
        .iter()
        .filter(|c| c.title.trim().eq_ignore_ascii_case(raw_title))
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0].clone());
    }
    let matches: Vec<&ChatSummary> = if !exact.is_empty() {
        exact
    } else {
        all.iter()
            .filter(|c| c.title.to_ascii_lowercase().contains(&needle))
            .collect()
    };
    match matches.len() {
        0 => Err(format!("No se encontró ningún chat cuyo título contenga `{raw_title}`.")),
        1 => Ok(matches[0].clone()),
        _ => {
            let list = matches
                .iter()
                .map(|c| format!("- `{}` ({} · {})", c.thread_id, c.title, c.project))
                .collect::<Vec<_>>()
                .join("\n");
            Err(format!(
                "Título ambiguo `{raw_title}` ({} coincidencias). Usa `thread_id` exacto:\n{list}",
                matches.len()
            ))
        }
    }
}

/// Encola/despacha un prompt a un chat existente preservando proyecto/modelo/engine.
/// Si `wait == true`, espera hasta `timeout_secs` a que aparezca un turno asistente nuevo y completado.
pub fn send_to_chat_in(
    base_dir: &Path,
    thread_id: &str,
    prompt: &str,
    wait: bool,
    timeout_secs: u64,
    profile: Option<orchestrator_core::PermissionProfile>,
) -> Result<serde_json::Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("`thread_id` es requerido para `cockpit_chats(action:'send')`.".into());
    }
    if prompt.trim().is_empty() {
        return Err("`prompt` no puede estar vacío.".into());
    }
    let before = read_chat_in(base_dir, tid, 1, "assistant", 400)?;
    let prev_assistant_turn = before.messages.last().map(|m| m.turn_id.clone());

    let dispatched = crate::offload::dispatch_local(
        prompt, None, Some(tid), None, None, None, profile, false,
    )?;

    if !wait {
        return Ok(serde_json::json!({
            "ok": true,
            "queued": true,
            "thread_id": tid,
            "dispatch": dispatched,
        }));
    }

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(5, 1800));
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
        if let Ok(cur) = read_chat_in(base_dir, tid, 1, "assistant", 12_000)
            && cur.status != "running"
            && let Some(last) = cur.messages.last()
            && prev_assistant_turn.as_deref() != Some(last.turn_id.as_str())
        {
            return Ok(serde_json::json!({
                "ok": true,
                "waited": true,
                "thread_id": tid,
                "turn_id": last.turn_id,
                "status": cur.status,
                "assistant_text": last.text,
                "error": last.error,
            }));
        }
    }
    Err(format!(
        "Timeout tras {timeout_secs}s esperando respuesta del chat `{tid}` (el turno sigue en curso)."
    ))
}
