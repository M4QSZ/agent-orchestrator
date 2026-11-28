//! Plan de tareas estructurado (`cockpit_tasks`) y consulta de delegaciones en segundo plano.

use super::*;

pub(super) fn tasks_jsonl_path() -> std::path::PathBuf {
    let root = std::env::var("COCKPIT_PROJECT_ROOT")
        .ok()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")));
    root.join(".cockpit").join("tasks.jsonl")
}

pub(super) fn load_persisted_task_plan(path: &std::path::Path) -> Option<orchestrator_core::TaskPlan> {
    let raw = std::fs::read_to_string(path).ok()?;
    for line in raw.lines().rev() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(t)
            && let Some(plan_val) = v.get("plan")
            && let Ok(plan) = serde_json::from_value::<orchestrator_core::TaskPlan>(plan_val.clone())
        {
            return Some(plan);
        }
    }
    None
}

pub(super) fn append_persisted_task_plan(path: &std::path::Path, plan: &orchestrator_core::TaskPlan) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tid = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
    let rec = json!({
        "ts": chrono::Utc::now().to_rfc3339(),
        "thread_id": tid,
        "plan": plan,
    });
    if let Ok(line) = serde_json::to_string(&rec)
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        use std::io::Write as _;
        let _ = writeln!(f, "{line}");
    }
}

fn bg_job_detail_json(job: &BackgroundDelegateJob) -> Value {
    let running_secs = if job.status == "running" {
        Some((chrono::Utc::now().timestamp() - job.started_at_utc).max(0))
    } else {
        None
    };
    json!({
        "ok": true,
        "task_id": job.task_id,
        "status": job.status,
        "engine": job.engine,
        "model": job.model,
        "mode": job.mode,
        "elapsed_secs": running_secs,
        "elapsed_ms": job.elapsed_ms,
        "timeout_secs": job.timeout_secs,
        "delegate_ok": job.ok,
        "modified_files": job.modified_files,
        "analyzed_files": job.analyzed_files,
        "input_tokens": job.input_tokens,
        "output_tokens": job.output_tokens,
        "report": job.report,
    })
}

pub(super) fn handle_bg_delegate_lookup(
    id_opt: Option<&str>,
    ids_opt: &[String],
    wait_secs: u64,
) -> Value {
    if !ids_opt.is_empty() {
        let deadline = Instant::now() + std::time::Duration::from_secs(wait_secs.min(120));
        loop {
            let mut results = Vec::with_capacity(ids_opt.len());
            let mut any_running = false;
            for tid in ids_opt {
                if let Some(job) = load_bg_delegate_job(tid) {
                    if job.status == "running" {
                        any_running = true;
                    }
                    results.push(bg_job_detail_json(&job));
                } else {
                    results.push(json!({
                        "ok": false,
                        "task_id": tid,
                        "status": "not_found",
                    }));
                }
            }
            if !any_running || Instant::now() >= deadline {
                return ok_text(
                    json!({
                        "ok": true,
                        "all_done": !any_running,
                        "background_delegates": results,
                    })
                    .to_string(),
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
    }
    if let Some(tid) = id_opt.map(str::trim).filter(|s| !s.is_empty()) {
        let deadline = Instant::now() + std::time::Duration::from_secs(wait_secs.min(120));
        loop {
            let Some(job) = load_bg_delegate_job(tid) else {
                return err_text(format!("Background delegate `{tid}` not found."));
            };
            if job.status != "running" || Instant::now() >= deadline {
                return ok_text(bg_job_detail_json(&job).to_string());
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
        }
    }
    let jobs: Vec<Value> = list_recent_bg_delegate_jobs(15)
        .into_iter()
        .map(|j| {
            json!({
                "task_id": j.task_id,
                "status": j.status,
                "engine": j.engine,
                "model": j.model,
                "mode": j.mode,
                "task_preview": j.task_preview,
                "elapsed_ms": j.elapsed_ms,
                "ok": j.ok,
                "modified_files": j.modified_files.len(),
                "analyzed_files": j.analyzed_files.len(),
            })
        })
        .collect();
    ok_text(json!({ "ok": true, "background_delegates": jobs }).to_string())
}

pub(super) fn handle_cockpit_tasks(args: &Value) -> Value {
    use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};
    use std::sync::{Mutex, OnceLock};

    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or(if args.get("tasks").is_some() { "set" } else { "update" })
        .to_ascii_lowercase();
    let req_id = args.get("id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let req_ids: Vec<String> = args
        .get("ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let wait_secs = args.get("wait_secs").and_then(Value::as_u64).unwrap_or(0);

    if matches!(action.as_str(), "delegate_status" | "delegates" | "delegate")
        || !req_ids.is_empty()
        || (action == "get" && req_id.is_some_and(|id| id.starts_with("bg-") || load_bg_delegate_job(id).is_some()))
    {
        return handle_bg_delegate_lookup(req_id, &req_ids, wait_secs);
    }

    let persist_path = tasks_jsonl_path();
    static SESSION_PLAN: OnceLock<Mutex<TaskPlan>> = OnceLock::new();
    let mutex = SESSION_PLAN.get_or_init(|| {
        Mutex::new(load_persisted_task_plan(&persist_path).unwrap_or_default())
    });
    let mut plan = mutex.lock().unwrap_or_else(|e| e.into_inner());

    let mut mutated = false;
    match action.as_str() {
        "get" => {}
        "complete" => {
            let target = args
                .get("id")
                .or_else(|| args.get("title"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !plan.complete_and_advance(target) {
                if let Some((incoming, _)) = TaskPlan::from_tool_input("cockpit_tasks", args) {
                    plan.merge_update(incoming, false);
                }
            }
            mutated = true;
        }
        "add" => {
            let parent_id = args.get("parent_id").and_then(Value::as_str);
            let title = args
                .get("title")
                .or_else(|| args.get("content"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if title.is_empty() {
                return err_text("cockpit_tasks(add) requires `title`.".into());
            }
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let status = args
                .get("status")
                .and_then(Value::as_str)
                .map(TaskStatus::from_str_loose)
                .unwrap_or(TaskStatus::Pending);
            let active_label = args
                .get("active_label")
                .and_then(Value::as_str)
                .map(str::to_string);
            let blocked_by = args
                .get("blocked_by")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            plan.upsert_child(
                parent_id,
                TaskNode {
                    id,
                    title,
                    status,
                    active_label,
                    blocked_by,
                    children: Vec::new(),
                },
            );
            mutated = true;
        }
        _ => {
            if let Some((incoming, replace)) = TaskPlan::from_tool_input("cockpit_tasks", args) {
                plan.merge_update(incoming, replace && action != "update");
                mutated = true;
            } else {
                return err_text("Provide `tasks` array or `id`/`title` + `status`.".into());
            }
        }
    }

    if mutated {
        append_persisted_task_plan(&persist_path, &plan);
    }

    let (done, total) = plan.leaf_counts();
    let active = plan.active_task_label();
    let unresolved_blockers = plan.unresolved_blockers();
    let bg_summary: Vec<Value> = if action == "get" {
        list_recent_bg_delegate_jobs(8)
            .into_iter()
            .map(|j| {
                json!({
                    "task_id": j.task_id,
                    "status": j.status,
                    "model": j.model,
                    "ok": j.ok,
                    "elapsed_ms": j.elapsed_ms,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut resp = json!({
        "ok": true,
        "done": done,
        "total": total,
        "active": active,
        "persisted_to": persist_path.to_string_lossy(),
        "unresolved_blockers": unresolved_blockers,
        "plan": *plan,
    });
    if !bg_summary.is_empty()
        && let Some(obj) = resp.as_object_mut()
    {
        obj.insert("background_delegates".into(), Value::Array(bg_summary));
    }
    ok_text(resp.to_string())
}
