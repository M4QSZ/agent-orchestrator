//! Plan de tareas estructurado (`cockpit_tasks`) y consulta de delegaciones en segundo plano.

use super::*;

fn tasks_jsonl_path() -> Result<std::path::PathBuf, String> {
    let root = if let Some(scope) = std::env::var_os("COCKPIT_COORD_PROJECT")
        .filter(|s| !s.is_empty() && std::env::var("COCKPIT_COORDINATOR").as_deref() == Ok("1"))
    {
        coordinator_root(std::path::Path::new(&scope))?
    } else if let Some(root) = std::env::var_os("COCKPIT_PROJECT_ROOT").filter(|s| !s.is_empty()) {
        let root = std::path::PathBuf::from(root);
        if !root.is_dir() { return Err(format!("Carpeta de tareas no disponible: {}", root.display())); }
        root
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?
    };
    Ok(root.join(".cockpit").join("tasks.jsonl"))
}

fn load_persisted_task_plan(path: &std::path::Path, thread: &str) -> std::io::Result<orchestrator_core::TaskPlan> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e),
    };
    for line in raw.lines().rev() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(t)
            && v["thread_id"].as_str().unwrap_or_default() == thread
            && let Some(plan_val) = v.get("plan")
            && let Ok(plan) = serde_json::from_value::<orchestrator_core::TaskPlan>(plan_val.clone())
        {
            return Ok(plan);
        }
    }
    Ok(Default::default())
}

fn append_persisted_task_plan(path: &std::path::Path, tid: &str, plan: &orchestrator_core::TaskPlan) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let rec = json!({
        "ts": chrono::Utc::now().to_rfc3339(),
        "thread_id": tid,
        "plan": plan,
    });
    use std::io::Write as _;
    let mut line = serde_json::to_vec(&rec)?;
    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&line)?;
    file.sync_data()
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

pub(super) fn handle_cockpit_tasks(args: &Value, depth: u32) -> Value {
    use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};
    use std::sync::Mutex;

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
        if depth > 0 {
            return err_text("Delegated runs only have a private checklist.".into());
        }
        return handle_bg_delegate_lookup(req_id, &req_ids, wait_secs);
    }

    // Read-only chats have an MCP session checklist. The UI receives normal
    // TaskPlanUpdated events, but this process must never write project files.
    let read_only = current_permission_profile() == orchestrator_core::PermissionProfile::SafeReadOnly;
    let thread = std::env::var("COCKPIT_THREAD_ID").unwrap_or_default();
    // Delegates inherit their parent's thread ID. Never let them replace its plan.
    let persist_path = if read_only || depth > 0 {
        None
    } else {
        match tasks_jsonl_path() {
            Ok(path) => Some(path),
            Err(e) => return err_text(e),
        }
    };
    static PLAN_IO: Mutex<Option<(String, TaskPlan)>> = Mutex::new(None);
    let mut session = PLAN_IO.lock().unwrap_or_else(|e| e.into_inner());
    let mut plan = if let Some(path) = &persist_path {
        match load_persisted_task_plan(path, &thread) {
            Ok(plan) => plan,
            Err(e) => return err_text(format!("{}: {e}", path.display())),
        }
    } else {
        session.as_ref().filter(|(tid, _)| tid == &thread)
            .map(|(_, plan)| plan.clone()).unwrap_or_default()
    };
    // Reject stale patches before touching the in-memory plan or its journal.
    if matches!(action.as_str(), "complete" | "update")
        && let Some(id) = req_id
        && !plan.contains_id(id)
    {
        return err_text("Unknown task ID. Read the plan with cockpit_tasks(get).".into());
    }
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
                return err_text("Task not found. Read the plan with cockpit_tasks(get).".into());
            }
            mutated = true;
        }
        "add" => {
            let parent_id = args.get("parent_id").and_then(Value::as_str);
            if parent_id.is_some_and(|id| !id.trim().is_empty() && !plan.contains_id(id)) {
                return err_text("Unknown parent task ID.".into());
            }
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
        if let Some(path) = &persist_path {
            if let Err(e) = append_persisted_task_plan(path, &thread, &plan) {
                return err_text(format!("No se guardó el plan en {}: {e}", path.display()));
            }
        } else {
            *session = Some((thread, plan.clone()));
        }
        let linked_cluster_id = args
            .get("cluster_task_id")
            .and_then(Value::as_u64)
            .or_else(|| {
                std::env::var("COCKPIT_CLUSTER_TASK_ID")
                    .ok()
                    .and_then(|s| s.trim().parse::<u64>().ok())
            });
        if let Some(cluster_task_id) = linked_cluster_id {
            let checklist = super::cluster::format_plan_compact_checklist(&plan);
            super::cluster::sync_checklist_to_cluster_async(cluster_task_id, checklist);
        }
    }
    drop(session);

    let (done, total) = plan.leaf_counts();
    let active = plan.active_task_label();
    let unresolved_blockers = plan.unresolved_blockers();
    let bg_summary: Vec<Value> = if depth == 0 && action == "get" {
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
        "persisted_to": persist_path.as_ref().map(|p| p.to_string_lossy()),
        "unresolved_blockers": unresolved_blockers,
        "plan": plan,
    });
    if !bg_summary.is_empty()
        && let Some(obj) = resp.as_object_mut()
    {
        obj.insert("background_delegates".into(), Value::Array(bg_summary));
    }
    ok_text(resp.to_string())
}

#[cfg(test)]
mod plan_tests {
    #[test]
    fn progress_without_desktop_or_project_writes() {
        with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
            for mode in ["full", "lazy", "code"] {
                let tools = apply_mcp_mode(tool_definitions_for_depth_full(false, 0), mode);
                assert!(tools.iter().any(|t| t["name"] == "cockpit_tasks"));
                assert!(!tools.iter().any(|t| t["name"] == "pc_run_command_queued"));
            }
            let send = |args: Value| -> Value {
                let r = dispatch_tool_with_depth("cockpit_tasks", &args, false, 0);
                serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
            };
            let r = send(json!({"action":"set","tasks":[{"id":"one","title":"Demo"}]}));
            assert_eq!(r["total"], 1);
            assert!(r["persisted_to"].is_null());
            send(json!({"action":"complete","id":"one"}));
            assert_eq!(send(json!({"action":"get"}))["done"], 1);
            assert!(is_readonly_blocked_tool("fs_patch", &json!({})));
            send(json!({"action":"set","tasks":[
                {"id":"p","title":"Parent","children":[{"id":"x","title":"Child"}]},
                {"id":"q","title":"Next"}
            ]}));
            let updated = send(json!({"action":"update","id":"x","status":"in_progress"}));
            assert_eq!(updated["total"], 2);
            assert_eq!(updated["active"], "Child");
            for args in [
                json!({"action":"update","id":"missing","status":"pending"}),
                json!({"action":"complete","id":"missing"}),
                json!({"action":"add","parent_id":"missing","title":"Invalid"}),
            ] {
                let r = dispatch_tool_with_depth("cockpit_tasks", &args, false, 0);
                assert_eq!(r["isError"], true);
                assert_eq!(send(json!({"action":"get"}))["plan"], updated["plan"]);
            }
            let completed = send(json!({"action":"complete","id":"x"}));
            assert_eq!(completed["done"], 1);
            assert_eq!(completed["active"], "Next");
        });
    }

    use super::*;

    #[test]
    fn plans_survive_reopen_and_stay_with_their_thread() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".cockpit/tasks.jsonl");
        let (plan, _) = orchestrator_core::TaskPlan::from_tool_input("cockpit_tasks",
            &json!({"tasks":[{"id":"demo","title":"Prueba","status":"pending"}]})).unwrap();
        append_persisted_task_plan(&file, "one", &plan).unwrap();
        assert!(load_persisted_task_plan(&file, "two").unwrap().is_empty());
        append_persisted_task_plan(&file, "two", &Default::default()).unwrap();
        assert_eq!(load_persisted_task_plan(&file, "one").unwrap().leaf_counts(), (0, 1));
        assert!(append_persisted_task_plan(dir.path(), "one", &plan).is_err());
    }
}
