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

const STALL_TOUCH_THRESHOLD: u32 = 3;
const MAX_IN_MEMORY_TASK_THREADS: usize = 64;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct TaskLifecycleMeta {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    evidence_by_id: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_id: Option<String>,
    #[serde(default)]
    active_touches: u32,
    #[serde(default)]
    updated_at_utc: i64,
}

fn load_persisted_task_state(
    path: &std::path::Path,
    thread: &str,
) -> std::io::Result<(orchestrator_core::TaskPlan, TaskLifecycleMeta)> {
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
            let meta = v
                .get("meta")
                .and_then(|m| serde_json::from_value::<TaskLifecycleMeta>(m.clone()).ok())
                .unwrap_or_default();
            return Ok((plan, meta));
        }
    }
    Ok(Default::default())
}

#[cfg(test)]
fn load_persisted_task_plan(path: &std::path::Path, thread: &str) -> std::io::Result<orchestrator_core::TaskPlan> {
    load_persisted_task_state(path, thread).map(|(plan, _)| plan)
}

fn append_persisted_task_state(
    path: &std::path::Path,
    tid: &str,
    plan: &orchestrator_core::TaskPlan,
    meta: &TaskLifecycleMeta,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let rec = json!({
        "ts": chrono::Utc::now().to_rfc3339(),
        "thread_id": tid,
        "plan": plan,
        "meta": meta,
    });
    use std::io::Write as _;
    let mut line = serde_json::to_vec(&rec)?;
    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(&line)?;
    file.sync_data()
}

#[cfg(test)]
fn append_persisted_task_plan(path: &std::path::Path, tid: &str, plan: &orchestrator_core::TaskPlan) -> std::io::Result<()> {
    append_persisted_task_state(path, tid, plan, &TaskLifecycleMeta::default())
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
        "run_id": job.run_id,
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

fn value_as_task_id(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    } else if let Some(n) = v.as_u64() {
        return Some(n.to_string());
    } else if let Some(n) = v.as_i64() {
        return Some(n.to_string());
    }
    None
}

// Validate the entire addition before merging anything into the existing journal.
fn append_batch(
    plan: &mut orchestrator_core::TaskPlan,
    parent: Option<&str>,
    args: &Value,
) -> Result<(), &'static str> {
    use orchestrator_core::TaskPlan;
    fn prepare(
        tasks: &mut [Value],
        plan: &TaskPlan,
        ids: &mut std::collections::HashSet<String>,
        next: &mut usize,
    ) -> Result<(), &'static str> {
        for task in tasks {
            if !task["title"].as_str().is_some_and(|s| !s.trim().is_empty()) {
                return Err("Each task in add requires a title.");
            }
            let id = match task.get("id") {
                Some(v) => value_as_task_id(v).ok_or("Expected a non-empty task ID.")?,
                None => loop {
                    *next += 1;
                    let candidate = format!("task-{next}");
                    if !plan.contains_id(&candidate) && !ids.contains(&candidate) {
                        break candidate;
                    }
                },
            };
            if plan.contains_id(&id) || !ids.insert(id.to_ascii_lowercase()) {
                return Err("Duplicate task ID. Use update for existing tasks.");
            }
            task["id"] = Value::String(id);
            if let Some(children) = task.get_mut("children") {
                prepare(
                    children.as_array_mut().ok_or("Invalid children.")?,
                    plan,
                    ids,
                    next,
                )?;
            } else {
                task["children"] = json!([]);
            }
        }
        Ok(())
    }
    let mut input = args.clone();
    let items = input["tasks"]
        .as_array_mut()
        .ok_or("Expected a tasks array.")?;
    prepare(items, plan, &mut Default::default(), &mut 0)?;
    let (batch, _) = TaskPlan::from_tool_input("cockpit_tasks", &input)
        .ok_or("Provide at least one task to add.")?;
    for task in batch.tasks {
        plan.upsert_child(parent, task);
    }
    Ok(())
}

pub(super) fn handle_cockpit_tasks(args: &Value, depth: u32) -> Value {
    // Agents sometimes nest a batch (`ops:[{args:{...}}]`) inside cockpit_tasks.
    if args.get("action").is_none()
        && let Some(ops) = args.get("ops").and_then(Value::as_array)
        && !ops.is_empty()
    {
        let results: Vec<Value> = ops
            .iter()
            .map(|op| handle_cockpit_tasks(op.get("args").unwrap_or(op), depth))
            .collect();
        let first_err = results
            .iter()
            .position(|r| r.get("isError").and_then(Value::as_bool) == Some(true));
        return match first_err {
            Some(i) => results[i].clone(),
            None => results.into_iter().last().unwrap_or_else(|| err_text("Empty ops.".into())),
        };
    }
    // Accept `items`/`steps` as aliases of `tasks`.
    if args.get("tasks").is_none()
        && let Some(alias) = ["items", "steps"].iter().find_map(|k| args.get(*k).filter(|v| v.is_array()))
    {
        let mut normalized = args.clone();
        normalized["tasks"] = alias.clone();
        return handle_cockpit_tasks_inner(&normalized, depth);
    }
    handle_cockpit_tasks_inner(args, depth)
}

fn arg_task_title(args: &Value) -> Option<String> {
    for key in ["title", "task", "content", "name", "text", "description"] {
        if let Some(s) = args
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_string());
        }
    }
    None
}

fn handle_cockpit_tasks_inner(args: &Value, depth: u32) -> Value {
    use orchestrator_core::{TaskNode, TaskPlan, TaskStatus};
    use std::sync::Mutex;

    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or(if args.get("tasks").is_some() { "set" } else { "update" })
        .to_ascii_lowercase();
    let req_id_owned = args.get("id").and_then(value_as_task_id);
    let req_id = req_id_owned.as_deref();
    let req_ids: Vec<String> = args
        .get("ids")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(value_as_task_id).collect())
        .unwrap_or_default();
    let wait_secs = args.get("wait_secs").and_then(Value::as_u64).unwrap_or(0);

    if matches!(action.as_str(), "delegate_steer" | "steer_delegate" | "steer") {
        if depth > 0 {
            return err_text("Only the coordinator (depth 0) can steer delegated subagents.".into());
        }
        let target_id = req_id.map(str::trim).filter(|s| !s.is_empty());
        let Some(target_id) = target_id else {
            return err_text("Missing `id` (background delegate `bg-...` or subagent `run_id`).".into());
        };
        let msg = args
            .get("message")
            .or_else(|| args.get("body"))
            .or_else(|| args.get("steer"))
            .or_else(|| args.get("text"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let Some(msg) = msg else {
            return err_text("Missing `message` for `delegate_steer`.".into());
        };
        let (resolved_run_id, task_id_opt) = if let Some(job) = load_bg_delegate_job(target_id) {
            if job.status != "running" {
                return ok_text(
                    json!({
                        "ok": true,
                        "action": "delegate_steer",
                        "task_id": job.task_id,
                        "run_id": job.run_id,
                        "status": job.status,
                        "delivered_to_inbox": false,
                        "already_stopped": true,
                        "hint": format!(
                            "Background delegate `{target_id}` is already `{}`; no further steering is needed. Check its final report with delegate_status if needed.",
                            job.status
                        ),
                    })
                    .to_string(),
                );
            }
            match job.run_id {
                Some(rid) if !rid.trim().is_empty() => (rid, Some(job.task_id)),
                _ => {
                    return err_text(format!(
                        "Background delegate `{target_id}` has no recorded `run_id` for live steering."
                    ));
                }
            }
        } else if let Some(sess) = crate::coordination::session(target_id) {
            if matches!(sess.status.as_str(), "Listo" | "Interrumpido" | "Error") {
                return ok_text(
                    json!({
                        "ok": true,
                        "action": "delegate_steer",
                        "run_id": sess.run_id,
                        "status": sess.status,
                        "delivered_to_inbox": false,
                        "already_stopped": true,
                        "hint": format!(
                            "Subagent `{target_id}` is already `{}`; no further steering is needed.",
                            sess.status
                        ),
                    })
                    .to_string(),
                );
            }
            (sess.run_id, None)
        } else {
            return err_text(format!("Running subagent `{target_id}` not found."));
        };
        return match crate::coordination::send_subagent_steer(&resolved_run_id, "coordinator", msg) {
            Ok(steer) => ok_text(
                json!({
                    "ok": true,
                    "action": "delegate_steer",
                    "task_id": task_id_opt,
                    "run_id": resolved_run_id,
                    "steer_id": steer.id,
                    "delivered_to_inbox": true,
                    "hint": "Injected into the subagent's next MCP tool response.",
                })
                .to_string(),
            ),
            Err(e) => err_text(e),
        };
    }

    if matches!(
        action.as_str(),
        "delegate_status" | "delegates" | "delegate" | "delegate_list" | "list_delegates"
    )
        || !req_ids.is_empty()
        || (matches!(action.as_str(), "get" | "list")
            && req_id.is_some_and(|id| id.starts_with("bg-") || load_bg_delegate_job(id).is_some()))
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
    // Concurrent test clients have no independent process environment.
    #[cfg(test)]
    let thread = format!("{thread}:{:?}", std::thread::current().id());
    // Delegates inherit their parent's thread ID. Never let them replace its plan.
    let persist_path = if read_only || depth > 0 || thread.trim().is_empty() {
        None
    } else {
        match tasks_jsonl_path() {
            Ok(path) => Some(path),
            Err(e) => return err_text(e),
        }
    };
    type SessionPlanMap = std::collections::HashMap<String, (TaskPlan, TaskLifecycleMeta)>;
    static PLAN_IO: std::sync::OnceLock<Mutex<SessionPlanMap>> = std::sync::OnceLock::new();
    let mut sessions = PLAN_IO
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut plan, mut meta) = if let Some(path) = &persist_path {
        match load_persisted_task_state(path, &thread) {
            Ok((disk_plan, disk_meta)) => {
                // Merge higher in-memory touch counter if same active_id so `get` polls track stalls without disk spam.
                let merged_meta = if let Some((_, mem_meta)) = sessions.get(&thread)
                    && mem_meta.active_id == disk_meta.active_id
                    && mem_meta.active_touches > disk_meta.active_touches
                {
                    let mut m = disk_meta;
                    m.active_touches = mem_meta.active_touches;
                    m
                } else {
                    disk_meta
                };
                (disk_plan, merged_meta)
            }
            Err(e) => return err_text(format!("{}: {e}", path.display())),
        }
    } else {
        sessions.get(&thread).cloned().unwrap_or_default()
    };
    // Reject stale patches before touching the in-memory plan or its journal.
    if matches!(action.as_str(), "complete" | "update")
        && let Some(id) = req_id
        && !plan.contains_id(id)
    {
        return err_text("Unknown task ID. Read the plan with cockpit_tasks(get).".into());
    }
    let evidence_opt = args
        .get("evidence")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(400).collect::<String>());
    let prev_active_id = plan.active_task_id();
    let prev_done = plan.leaf_counts().0;
    let now_utc = chrono::Utc::now().timestamp();
    let mut mutated = false;
    let mut verification_warning: Option<String> = None;
    let mut made_progress = false;

    match action.as_str() {
        "get" | "list" => {}
        "complete" => {
            let target_owned = req_id_owned
                .clone()
                .or_else(|| arg_task_title(args))
                .unwrap_or_default();
            let target = target_owned.as_str();
            let resolved_id = plan.resolve_task_id(target);
            if !plan.complete_and_advance(target) {
                return err_text("Task not found. Read the plan with cockpit_tasks(get).".into());
            }
            if let Some(ev) = evidence_opt.clone() {
                if let Some(rid) = resolved_id {
                    meta.evidence_by_id.insert(rid, ev);
                }
            } else {
                verification_warning = Some(
                    "Task completed without `evidence`. Always verify via check/diff/test and pass `evidence` on cockpit_tasks(action:'complete', id, evidence:'...').".into(),
                );
            }
            mutated = true;
            made_progress = true;
        }
        "add" if args.get("tasks").is_some() => {
            let parent_owned = args.get("parent_id").and_then(value_as_task_id);
            let parent = parent_owned.as_deref();
            if parent.is_some_and(|id| !plan.contains_id(id)) {
                return err_text("Unknown parent task ID.".into());
            }
            match append_batch(&mut plan, parent, args) {
                Ok(()) => {
                    mutated = true;
                    made_progress = true;
                }
                Err(message) => return err_text(message.into()),
            }
        }
        "add" => {
            let parent_owned = args.get("parent_id").and_then(value_as_task_id);
            let parent_id = parent_owned.as_deref();
            if parent_id.is_some_and(|id| !plan.contains_id(id)) {
                return err_text("Unknown parent task ID.".into());
            }
            let title = arg_task_title(args).unwrap_or_default();
            if title.is_empty() {
                return err_text("cockpit_tasks(add) requires `title`.".into());
            }
            let id = req_id_owned.clone().unwrap_or_default();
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
                .map(|arr| arr.iter().filter_map(value_as_task_id).collect::<Vec<_>>())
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
            made_progress = true;
        }
        _ => {
            let status_completed = action == "update"
                && args.get("tasks").is_none()
                && args
                    .get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|s| TaskStatus::from_str_loose(s) == TaskStatus::Completed);
            if status_completed {
                let target_owned = req_id_owned
                    .clone()
                    .or_else(|| arg_task_title(args))
                    .unwrap_or_default();
                let target = target_owned.as_str();
                let resolved_id = plan.resolve_task_id(target);
                if !plan.complete_and_advance(target) {
                    return err_text("Task not found. Read the plan with cockpit_tasks(get).".into());
                }
                if let Some(ev) = evidence_opt.clone() {
                    if let Some(rid) = resolved_id {
                        meta.evidence_by_id.insert(rid, ev);
                    }
                } else {
                    verification_warning = Some(
                        "Task marked completed without `evidence`. Pass `evidence` with verification output when completing steps.".into(),
                    );
                }
                mutated = true;
                made_progress = true;
            } else if let Some((incoming, replace)) = TaskPlan::from_tool_input("cockpit_tasks", args) {
                let is_replace = replace && action != "update";
                plan.merge_update(incoming, is_replace);
                if is_replace {
                    meta.evidence_by_id.retain(|id, _| plan.contains_id(id));
                    meta.active_touches = 0;
                    made_progress = true;
                }
                mutated = true;
            } else {
                return err_text("Provide `tasks` array or `id`/`title` + `status`.".into());
            }
        }
    }

    let next_active_id = plan.active_task_id();
    let new_done = plan.leaf_counts().0;
    if new_done > prev_done || next_active_id != prev_active_id {
        made_progress = true;
    }

    if let Some(cur_id) = next_active_id.as_ref() {
        if made_progress || meta.active_id.as_deref() != Some(cur_id.as_str()) {
            meta.active_id = Some(cur_id.clone());
            meta.active_touches = if matches!(action.as_str(), "get" | "list" | "update") && !made_progress {
                1
            } else {
                0
            };
        } else if matches!(action.as_str(), "get" | "list" | "update") {
            meta.active_touches = meta.active_touches.saturating_add(1);
        }
    } else {
        meta.active_id = None;
        meta.active_touches = 0;
    }
    if mutated || meta.updated_at_utc == 0 {
        meta.updated_at_utc = now_utc;
    }

    let stalled = next_active_id.is_some() && meta.active_touches >= STALL_TOUCH_THRESHOLD;
    let stall_hint = if stalled {
        next_active_id.as_deref().map(|id| {
            format!(
                "Step `{id}` has been `in_progress` across {} checks without progress. Run a concrete check/diff/test and call cockpit_tasks(action:'complete', id:'{id}', evidence:'...'), split it into smaller subtasks, or mark it `blocked`.",
                meta.active_touches
            )
        })
    } else {
        None
    };

    // Keep in-memory session map bounded to prevent RAM leaks over long sessions.
    if sessions.len() >= MAX_IN_MEMORY_TASK_THREADS && !sessions.contains_key(&thread) {
        if let Some(oldest_key) = sessions
            .iter()
            .min_by_key(|(_, (_, m))| m.updated_at_utc)
            .map(|(k, _)| k.clone())
        {
            sessions.remove(&oldest_key);
        }
    }
    sessions.insert(thread.clone(), (plan.clone(), meta.clone()));

    if mutated {
        if let Some(path) = &persist_path {
            if let Err(e) = append_persisted_task_state(path, &thread, &plan, &meta) {
                return err_text(format!("No se guardó el plan en {}: {e}", path.display()));
            }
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
    drop(sessions);

    let (done, total) = plan.leaf_counts();
    let active = plan.active_task_label();
    let remaining_pending = plan.remaining_pending_count();
    let unresolved_blockers = plan.unresolved_blockers();
    let bg_summary: Vec<Value> = if depth == 0 && matches!(action.as_str(), "get" | "list") {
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
        "next_active_id": next_active_id,
        "remaining_pending": remaining_pending,
        "stalled": stalled,
        "persisted_to": persist_path.as_ref().map(|p| p.to_string_lossy()),
        "unresolved_blockers": unresolved_blockers,
        "plan": plan,
    });
    if let Some(obj) = resp.as_object_mut() {
        if let Some(hint) = stall_hint {
            obj.insert("stall_hint".into(), Value::String(hint));
        }
        if let Some(warn) = verification_warning {
            obj.insert("verification_warning".into(), Value::String(warn));
        }
        if !meta.evidence_by_id.is_empty() {
            obj.insert("evidence".into(), json!(meta.evidence_by_id));
        }
        if !bg_summary.is_empty() {
            obj.insert("background_delegates".into(), Value::Array(bg_summary));
        }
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

    #[test]
    fn append_batch_preserves_active_and_rejects_partial_writes() {
        let mut plan = orchestrator_core::TaskPlan::default();
        let batch = |tasks: Value| json!({"action":"add", "tasks":tasks});
        append_batch(&mut plan, None, &batch(json!([{"id":"a","title":"Current","status":"in_progress"}]))).unwrap();
        append_batch(&mut plan, None, &batch(json!([
            {"id":"b","title":"Next","blocked_by":["a"]}, {"title":"Later"}
        ]))).unwrap();
        assert_eq!(plan.tasks.len(), 3);
        assert_eq!(plan.tasks[1].blocked_by, ["a"]);
        assert_eq!(plan.active_task_id().as_deref(), Some("a"));
        for invalid in [json!({"title":"Duplicate","id":"A"}), json!({"title":" "}),
            json!({"title":"Parent","children":[{"id":"b","title":"Duplicate child"}]})] {
            assert!(append_batch(&mut plan, None, &batch(json!([{"title":"Partial"},invalid]))).is_err());
            assert_eq!(plan.tasks.len(), 3);
        }
    }

    #[test]
    fn tasks_lifecycle_records_evidence_advances_unblocked_and_detects_stalls() {
        with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
            let send = |args: Value| -> Value {
                let r = dispatch_tool_with_depth("cockpit_tasks", &args, false, 0);
                serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
            };
            let init = send(json!({
                "action": "set",
                "tasks": [
                    {"id": "step-1", "title": "Implement parser", "status": "in_progress"},
                    {"id": "step-2", "title": "Deploy", "status": "pending", "blocked_by": ["step-3"]},
                    {"id": "step-3", "title": "Run tests", "status": "pending"}
                ]
            }));
            assert_eq!(init["next_active_id"], "step-1");
            assert_eq!(init["remaining_pending"], 3);
            assert_eq!(init["stalled"], false);

            // 3 consecutive `get` touches on the same in_progress step without progress triggers stall hint.
            assert_eq!(send(json!({"action": "get"}))["stalled"], false);
            assert_eq!(send(json!({"action": "get"}))["stalled"], false);
            let stalled = send(json!({"action": "get"}));
            assert_eq!(stalled["stalled"], true);
            assert!(stalled["stall_hint"].as_str().unwrap().contains("step-1"));

            // Complete with verification evidence: clears stall, records evidence, skips blocked step-2 -> advances to step-3.
            let done1 = send(json!({
                "action": "complete",
                "id": "step-1",
                "evidence": "cargo test -p orchestrator-core passed (42/42)"
            }));
            assert_eq!(done1["stalled"], false);
            assert_eq!(done1["next_active_id"], "step-3");
            assert_eq!(done1["remaining_pending"], 2);
            assert!(done1.get("verification_warning").is_none());
            assert_eq!(
                done1["evidence"]["step-1"],
                "cargo test -p orchestrator-core passed (42/42)"
            );

            // Completing without evidence still succeeds & advances, but surfaces a verification_warning.
            let done3 = send(json!({"action": "complete", "id": "step-3"}));
            assert_eq!(done3["next_active_id"], "step-2");
            assert_eq!(done3["remaining_pending"], 1);
            assert!(done3["verification_warning"].as_str().is_some());

            // delegate_list / list_delegates route to background delegate lookup (never checklist error).
            for alias in ["delegate_list", "list_delegates"] {
                let res = dispatch_tool_with_depth("cockpit_tasks", &json!({"action": alias}), false, 0);
                assert_ne!(
                    res.get("isError").and_then(Value::as_bool),
                    Some(true),
                    "alias {alias} should not error: {res}"
                );
            }
        });
    }

    #[test]
    fn tasks_accepts_numeric_ids_for_complete_and_update() {
        with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
            let send = |args: Value| -> Value {
                let r = dispatch_tool_with_depth("cockpit_tasks", &args, false, 0);
                assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "unexpected error: {r}");
                serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
            };
            send(json!({
                "action": "set",
                "tasks": [
                    {"id": 1, "title": "First", "status": "in_progress"},
                    {"id": 2, "title": "Second", "status": "pending"}
                ]
            }));
            let done1 = send(json!({"action": "complete", "id": 1, "evidence": "ok"}));
            assert_eq!(done1["done"], 1);
            assert_eq!(done1["next_active_id"], "2");
            let done2 = send(json!({"action": "update", "id": 2, "status": "completed", "evidence": "ok2"}));
            assert_eq!(done2["done"], 2);
            assert_eq!(done2["remaining_pending"], 0);
        });
    }

    #[test]
    fn tasks_accepts_items_alias_and_nested_ops() {
        with_permission_profile_for_test(orchestrator_core::PermissionProfile::SafeReadOnly, || {
            let send = |args: Value| -> Value {
                let r = dispatch_tool_with_depth("cockpit_tasks", &args, false, 0);
                assert_ne!(r.get("isError").and_then(Value::as_bool), Some(true), "unexpected error: {r}");
                serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
            };
            send(json!({"action": "set", "tasks": [{"id": "a", "title": "A", "status": "in_progress"}]}));
            let added = send(json!({"action": "add", "items": [{"title": "B"}, {"title": "C"}]}));
            assert_eq!(added["total"], 3);
            let done = send(json!({"ops": [{"args": {"action": "complete", "id": "a", "evidence": "ok"}}]}));
            assert_eq!(done["done"], 1);
            let listed = send(json!({"action": "list"}));
            assert_eq!(listed["ok"], true);
            assert_eq!(listed["done"], 1);
            assert_eq!(listed["total"], 3);
            let added_via_task = send(json!({"action": "add", "task": "4B: Inspeccionar PNGs"}));
            assert_eq!(added_via_task["total"], 4);
        });
    }
}
