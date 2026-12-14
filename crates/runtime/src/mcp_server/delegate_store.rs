//! Almacén persistente en disco y memoria para subagentes delegados en segundo plano.

use super::*;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct BackgroundDelegateJob {
    pub(super) task_id: String,
    pub(super) status: String,
    pub(super) engine: String,
    pub(super) model: String,
    pub(super) mode: String,
    pub(super) working_dir: String,
    pub(super) task_preview: String,
    pub(super) started_at_utc: i64,
    pub(super) finished_at_utc: Option<i64>,
    pub(super) elapsed_ms: Option<u64>,
    pub(super) timeout_secs: u64,
    pub(super) ok: Option<bool>,
    pub(super) report: Option<String>,
    pub(super) modified_files: Vec<String>,
    pub(super) analyzed_files: Vec<String>,
    pub(super) tool_steps: Vec<String>,
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
    #[serde(default)]
    pub(super) owner_pid: Option<u32>,
}

fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if pid == std::process::id() {
        return true;
    }
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let target = Pid::from_u32(pid);
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[target]),
        true,
        ProcessRefreshKind::nothing(),
    );
    sys.process(target).is_some()
}

pub(super) fn reconcile_orphaned_bg_job(job: &mut BackgroundDelegateJob) -> bool {
    if job.status != "running" {
        return false;
    }
    let now = chrono::Utc::now().timestamp();
    let owner_dead = job
        .owner_pid
        .is_some_and(|pid| pid != std::process::id() && !is_pid_alive(pid));
    let stale_limit = job.timeout_secs.saturating_add(240) as i64;
    let overdue = now.saturating_sub(job.started_at_utc) > stale_limit;
    if !owner_dead && !overdue {
        return false;
    }
    job.status = "interrupted".into();
    job.ok = Some(false);
    job.finished_at_utc = Some(now);
    job.elapsed_ms = Some((now.saturating_sub(job.started_at_utc).max(0) as u64).saturating_mul(1000));
    if job.report.as_deref().is_none_or(|s| s.trim().is_empty()) {
        job.report = Some(
            "[Interrumpido: el servidor MCP / Cockpit se reinició o cerró mientras este subagente seguía corriendo. Revisa archivos ya editados en disco antes de relanzar.]"
                .into(),
        );
    }
    true
}

pub(super) fn bg_delegates_dir() -> std::path::PathBuf {
    skills::app_data_dir().join("bg_delegates")
}

pub(super) fn bg_delegate_store() -> &'static std::sync::Mutex<BTreeMap<String, BackgroundDelegateJob>> {
    static STORE: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, BackgroundDelegateJob>>> =
        std::sync::OnceLock::new();
    STORE.get_or_init(|| std::sync::Mutex::new(BTreeMap::new()))
}

pub(super) fn bg_delegate_path(task_id: &str) -> std::path::PathBuf {
    let safe: String = task_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    bg_delegates_dir().join(format!("{safe}.json"))
}

const MAX_IN_MEMORY_BG_JOBS: usize = 48;
const MAX_BG_REPORT_BYTES: usize = 64 * 1024;

pub(super) fn cap_bg_report(report: Option<String>) -> Option<String> {
    let raw = report?;
    if raw.len() <= MAX_BG_REPORT_BYTES {
        return Some(raw);
    }
    let head_cap = MAX_BG_REPORT_BYTES / 2;
    let tail_cap = MAX_BG_REPORT_BYTES / 2 - 96;
    let mut head_end = head_cap.min(raw.len());
    while head_end > 0 && !raw.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = raw.len().saturating_sub(tail_cap);
    while tail_start < raw.len() && !raw.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    Some(format!(
        "{}\n\n[... report truncated ({} bytes omitted for RAM/token efficiency) ...]\n\n{}",
        &raw[..head_end],
        raw.len().saturating_sub(head_end + (raw.len() - tail_start)),
        &raw[tail_start..]
    ))
}

pub(super) fn insert_bg_job_bounded(
    map: &mut BTreeMap<String, BackgroundDelegateJob>,
    mut job: BackgroundDelegateJob,
) {
    job.report = cap_bg_report(job.report);
    map.insert(job.task_id.clone(), job);
    while map.len() > MAX_IN_MEMORY_BG_JOBS {
        let evict_id = map
            .values()
            .filter(|j| j.status != "running")
            .min_by_key(|j| j.started_at_utc)
            .or_else(|| map.values().min_by_key(|j| j.started_at_utc))
            .map(|j| j.task_id.clone());
        let Some(id) = evict_id else { break };
        map.remove(&id);
    }
}

pub(super) fn save_bg_delegate_job(job: &BackgroundDelegateJob) {
    let mut bounded = job.clone();
    bounded.report = cap_bg_report(bounded.report);
    if let Ok(mut guard) = bg_delegate_store().lock() {
        insert_bg_job_bounded(&mut guard, bounded.clone());
    }
    let dir = bg_delegates_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(bytes) = serde_json::to_vec_pretty(&bounded) {
        let _ = crate::workspace_state::atomic_write_bytes(&bg_delegate_path(&bounded.task_id), &bytes);
    }
}

pub(super) fn load_bg_delegate_job(task_id: &str) -> Option<BackgroundDelegateJob> {
    if let Ok(raw) = std::fs::read_to_string(bg_delegate_path(task_id))
        && let Ok(mut job) = serde_json::from_str::<BackgroundDelegateJob>(&raw)
    {
        if reconcile_orphaned_bg_job(&mut job) {
            save_bg_delegate_job(&job);
        } else if let Ok(mut guard) = bg_delegate_store().lock() {
            insert_bg_job_bounded(&mut guard, job.clone());
        }
        return Some(job);
    }
    let mut mem_job = bg_delegate_store()
        .lock()
        .ok()
        .and_then(|g| g.get(task_id).cloned())?;
    if reconcile_orphaned_bg_job(&mut mem_job) {
        save_bg_delegate_job(&mem_job);
    }
    Some(mem_job)
}

pub(super) fn list_recent_bg_delegate_jobs(limit: usize) -> Vec<BackgroundDelegateJob> {
    let mut by_id = BTreeMap::<String, BackgroundDelegateJob>::new();
    if let Ok(guard) = bg_delegate_store().lock() {
        for (k, v) in guard.iter() {
            by_id.insert(k.clone(), v.clone());
        }
    }
    if let Ok(rd) = std::fs::read_dir(bg_delegates_dir()) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json")
                && let Ok(raw) = std::fs::read_to_string(&p)
                && let Ok(job) = serde_json::from_str::<BackgroundDelegateJob>(&raw)
            {
                by_id.insert(job.task_id.clone(), job);
            }
        }
    }
    let mut jobs: Vec<BackgroundDelegateJob> = by_id.into_values().collect();
    for job in &mut jobs {
        if reconcile_orphaned_bg_job(job) {
            save_bg_delegate_job(job);
        }
    }
    jobs.sort_by(|a, b| b.started_at_utc.cmp(&a.started_at_utc));
    jobs.truncate(limit);
    jobs
}

pub(super) struct DelegateRunParams {
    pub(super) spec: orchestrator_core::AgentLaunchSpec,
    pub(super) kind: orchestrator_core::AgentKind,
    pub(super) model: String,
    pub(super) auto_reason: Option<String>,
    pub(super) read_only: bool,
    pub(super) timeout_secs: u64,
    pub(super) background: bool,
    pub(super) task_text: String,
    pub(super) delegate_task_class: router::TaskClass,
    pub(super) cascade_enabled: bool,
    pub(super) verify_cmd: Option<String>,
    pub(super) active_worktree: Option<crate::worktree::WorktreeInfo>,
}

pub(super) struct DelegateRunOutcome {
    pub(super) ok: bool,
    pub(super) timed_out: bool,
    pub(super) report: String,
    pub(super) modified_files: Vec<String>,
    pub(super) analyzed_files: Vec<String>,
    pub(super) tool_steps: Vec<String>,
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
    pub(super) elapsed_ms: u64,
}

#[cfg(test)]
mod cache_bounds_tests {
    use super::*;

    #[test]
    fn bg_delegate_store_bounds_entries_and_caps_oversized_reports() {
        let mut map = BTreeMap::new();
        for i in 0..(MAX_IN_MEMORY_BG_JOBS + 16) {
            let job = BackgroundDelegateJob {
                task_id: format!("bg-{i:04}"),
                status: if i == MAX_IN_MEMORY_BG_JOBS + 15 { "running".into() } else { "completed".into() },
                engine: "Codex CLI".into(),
                model: "gpt-6.2-sol".into(),
                mode: "edición".into(),
                working_dir: ".".into(),
                task_preview: "demo".into(),
                started_at_utc: i as i64,
                finished_at_utc: None,
                elapsed_ms: Some(10),
                timeout_secs: 60,
                ok: Some(true),
                report: Some("x".repeat(MAX_BG_REPORT_BYTES + 10_000)),
                modified_files: Vec::new(),
                analyzed_files: Vec::new(),
                tool_steps: Vec::new(),
                input_tokens: 0,
                output_tokens: 0,
                owner_pid: None,
            };
            insert_bg_job_bounded(&mut map, job);
        }
        assert_eq!(map.len(), MAX_IN_MEMORY_BG_JOBS);
        assert!(!map.contains_key("bg-0000"));
        let newest = map.get(&format!("bg-{:04}", MAX_IN_MEMORY_BG_JOBS + 15)).unwrap();
        let rep = newest.report.as_deref().unwrap();
        assert!(rep.len() <= MAX_BG_REPORT_BYTES + 256);
        assert!(rep.contains("report truncated"));
    }
}

