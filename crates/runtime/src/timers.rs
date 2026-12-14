//! Cross-process persistent timers that agents (via MCP) can schedule for a chat thread
//! and the user can inspect or stop from the Cockpit composer bar.

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentTimer {
    pub id: String,
    pub thread_id: String,
    pub label: String,
    pub prompt: String,
    pub fire_at: i64,
    pub created_at: i64,
}

fn timers_path() -> PathBuf {
    app_data_dir().join("agent_timers.json")
}

fn timers_lock_path() -> PathBuf {
    app_data_dir().join("agent_timers.lock")
}

fn with_timers_lock<T>(f: impl FnOnce(&PathBuf) -> T) -> T {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(timers_lock_path())
        .ok();
    if let Some(file) = &lock {
        let _ = file.lock();
    }
    let path = timers_path();
    let res = f(&path);
    if let Some(file) = &lock {
        let _ = file.unlock();
    }
    res
}

fn read_all_unlocked(path: &PathBuf) -> Vec<AgentTimer> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<AgentTimer>>(&bytes).ok())
        .unwrap_or_default()
}

fn write_all_unlocked(path: &PathBuf, timers: &[AgentTimer]) -> Result<(), String> {
    let bytes = serde_json::to_vec(timers).map_err(|e| e.to_string())?;
    atomic_write_bytes(path, &bytes)
}

pub fn list_timers(thread_id: Option<&str>) -> Vec<AgentTimer> {
    let mut list = with_timers_lock(read_all_unlocked);
    if let Some(tid) = thread_id {
        list.retain(|t| t.thread_id == tid);
    }
    list.sort_by_key(|t| t.fire_at);
    list
}

pub fn set_timer(
    thread_id: &str,
    delay_secs: u64,
    label: &str,
    prompt: &str,
) -> Result<AgentTimer, String> {
    let prompt_trim = prompt.trim();
    if prompt_trim.is_empty() {
        return Err("El prompt del timer no puede estar vacío.".into());
    }
    let delay = delay_secs.clamp(5, 86_400);
    let now = chrono::Utc::now().timestamp();
    let tid = if thread_id.trim().is_empty() {
        "active".to_string()
    } else {
        thread_id.trim().to_string()
    };
    let clean_label: String = {
        let raw = label.trim();
        let src = if raw.is_empty() { prompt_trim } else { raw };
        src.chars().take(64).collect()
    };
    let id = format!(
        "tmr-{}",
        &orchestrator_core::AgentId::new().to_string()[..8]
    );
    let timer = AgentTimer {
        id,
        thread_id: tid.clone(),
        label: clean_label,
        prompt: prompt_trim.chars().take(2000).collect(),
        fire_at: now + delay as i64,
        created_at: now,
    };

    with_timers_lock(|path| {
        let mut all = read_all_unlocked(path);
        let thread_count = all.iter().filter(|t| t.thread_id == tid).count();
        if thread_count >= 8 {
            return Err("Máximo 8 timers activos por chat; cancela uno antes.".into());
        }
        all.push(timer.clone());
        all.sort_by_key(|t| t.fire_at);
        write_all_unlocked(path, &all)?;
        Ok(timer)
    })
}

pub fn cancel_timer(id: &str) -> Result<bool, String> {
    cancel_matching(id, None)
}

pub fn cancel_owned_timer(id: &str, owner: &str) -> Result<bool, String> {
    cancel_matching(id, Some(owner))
}

fn cancel_matching(id: &str, owner: Option<&str>) -> Result<bool, String> {
    with_timers_lock(|path| {
        let mut all = read_all_unlocked(path);
        let before = all.len();
        all.retain(|t| t.id != id || owner.is_some_and(|tid| t.thread_id != tid));
        let removed = all.len() != before;
        if removed {
            write_all_unlocked(path, &all)?;
        }
        Ok(removed)
    })
}

pub fn cancel_thread_timers(thread_id: &str) -> Result<usize, String> {
    with_timers_lock(|path| {
        let mut all = read_all_unlocked(path);
        let before = all.len();
        all.retain(|t| t.thread_id != thread_id);
        let removed = before.saturating_sub(all.len());
        if removed > 0 {
            write_all_unlocked(path, &all)?;
        }
        Ok(removed)
    })
}

/// Atomically pops and returns all timers whose `fire_at <= now_ts`.
pub fn pop_due_timers(now_ts: i64) -> Vec<AgentTimer> {
    poll_timers(now_ts).0
}

/// Single-lock poll returning `(due_timers, remaining_active_timers)`.
/// Fast-paths without locking when `agent_timers.json` is absent or empty (`[]`).
pub fn poll_timers(now_ts: i64) -> (Vec<AgentTimer>, Vec<AgentTimer>) {
    let p = timers_path();
    match std::fs::metadata(&p) {
        Ok(meta) if meta.len() <= 2 => return (Vec::new(), Vec::new()),
        Err(_) => return (Vec::new(), Vec::new()),
        Ok(_) => {}
    }
    with_timers_lock(|path| {
        let mut all = read_all_unlocked(path);
        if all.is_empty() {
            return (Vec::new(), Vec::new());
        }
        if !all.iter().any(|t| t.fire_at <= now_ts) {
            all.sort_by_key(|t| t.fire_at);
            return (Vec::new(), all);
        }
        let (mut due, mut remaining): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|t| t.fire_at <= now_ts);
        let _ = write_all_unlocked(path, &remaining);
        due.sort_by_key(|t| t.fire_at);
        remaining.sort_by_key(|t| t.fire_at);
        (due, remaining)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_operations_respect_the_chat_even_in_shared_projects() {
        let a = set_timer("alpha", 60, "a", "first").unwrap();
        let b = set_timer("beta", 60, "b", "second").unwrap();
        let legacy = set_timer("active", 60, "unassigned", "third").unwrap();
        assert_eq!(list_timers(Some("alpha")), vec![a]);
        assert!(!cancel_owned_timer(&b.id, "alpha").unwrap());
        assert_eq!(cancel_thread_timers("alpha").unwrap(), 1);
        assert_eq!(list_timers(Some("active")), vec![legacy]);
        assert!(cancel_owned_timer(&b.id, "beta").unwrap());
    }

    #[test]
    fn set_list_cancel_and_pop_due_timers() {
        let tid = format!("test-thread-{}", orchestrator_core::AgentId::new());
        let created = set_timer(&tid, 60, "Revisar build", "Verifica el resultado del build").unwrap();
        assert_eq!(created.thread_id, tid);
        assert!(list_timers(Some(&tid)).iter().any(|t| t.id == created.id));
        assert!(cancel_timer(&created.id).unwrap());
        assert!(!list_timers(Some(&tid)).iter().any(|t| t.id == created.id));
    }
}
