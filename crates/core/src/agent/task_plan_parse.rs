//! Parsers de entradas de herramientas de tareas (Claude, Codex, OpenCode, Antigravity, MCP).

use super::task_plan::{TaskNode, TaskPlan, TaskStatus};

impl TaskPlan {
    pub(super) fn parse_node_value(v: &serde_json::Value, fallback_id: String) -> Option<TaskNode> {
        if let Some(s) = v.as_str() {
            let title = s.trim();
            if title.is_empty() {
                return None;
            }
            return Some(TaskNode {
                id: fallback_id,
                title: title.to_string(),
                status: TaskStatus::Pending,
                active_label: None,
                blocked_by: Vec::new(),
                children: Vec::new(),
            });
        }
        let obj = v.as_object()?;
        let title = obj
            .get("title")
            .or_else(|| obj.get("content"))
            .or_else(|| obj.get("step"))
            .or_else(|| obj.get("subject"))
            .or_else(|| obj.get("text"))
            .or_else(|| obj.get("name"))
            .and_then(|s| s.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_default()
            .to_string();
        let id = obj
            .get("id")
            .or_else(|| obj.get("taskId"))
            .and_then(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            })
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_id);
        if title.is_empty() && id.is_empty() {
            return None;
        }
        let status = if let Some(done) = obj.get("completed").and_then(|b| b.as_bool()) {
            if done {
                TaskStatus::Completed
            } else {
                TaskStatus::Pending
            }
        } else if let Some(st) = obj.get("status").and_then(|s| s.as_str()) {
            TaskStatus::from_str_loose(st)
        } else {
            TaskStatus::Pending
        };
        let active_label = obj
            .get("active_label")
            .or_else(|| obj.get("activeForm"))
            .or_else(|| obj.get("active_form"))
            .and_then(|s| s.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let blocked_by = obj
            .get("blocked_by")
            .or_else(|| obj.get("blockedBy"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| {
                        x.as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let children = obj
            .get("children")
            .or_else(|| obj.get("subtasks"))
            .or_else(|| obj.get("phases"))
            .or_else(|| obj.get("tasks"))
            .and_then(|c| c.as_array())
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .filter_map(|(ix, child)| {
                        Self::parse_node_value(child, format!("{id}.{}", ix + 1))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Some(TaskNode {
            id,
            title,
            status,
            active_label,
            blocked_by,
            children,
        })
    }

    /// Parsea entradas de herramientas de tareas de Claude (`TodoWrite`, `TaskCreate`, `TaskUpdate`),
    /// Codex (`update_plan`), OpenCode (`todowrite`), Antigravity (`update_steps`, `task_boundary`)
    /// y Cockpit MCP (`cockpit_tasks`, `call_mcp_tool`, `cockpit_execute`, `cockpit_batch`).
    /// Devuelve `(plan, replace)`.
    pub fn from_tool_input(tool_name: &str, input: &serde_json::Value) -> Option<(Self, bool)> {
        let lower = tool_name.trim().to_ascii_lowercase();
        let after_colon = lower.rsplit(':').next().unwrap_or(&lower);
        let after_dunder = after_colon.rsplit("__").next().unwrap_or(after_colon);
        let short = after_dunder.rsplit('/').next().unwrap_or(after_dunder);
        if matches!(short, "call_mcp_tool" | "cockpit_execute" | "cockpit_batch") {
            let mut acc: Option<(Self, bool)> = None;
            for (inner_name, inner_args) in
                super::stream_helpers::unwrap_mcp_tool_invocations(tool_name, input)
            {
                if let Some((plan, replace)) = Self::from_tool_input_direct(&inner_name, &inner_args)
                {
                    match &mut acc {
                        None => acc = Some((plan, replace)),
                        Some((existing, existing_replace)) => {
                            if replace {
                                *existing = plan;
                                *existing_replace = true;
                            } else {
                                existing.merge_update(plan, false);
                            }
                        }
                    }
                }
            }
            return acc;
        }
        Self::from_tool_input_direct(tool_name, input)
    }

    fn from_tool_input_direct(tool_name: &str, input: &serde_json::Value) -> Option<(Self, bool)> {
        let lower = tool_name.trim().to_ascii_lowercase();
        let after_colon = lower.rsplit(':').next().unwrap_or(&lower);
        let after_dunder = after_colon.rsplit("__").next().unwrap_or(after_colon);
        let short = after_dunder.rsplit('/').next().unwrap_or(after_dunder);
        let normalized = if short.ends_with("cockpit_tasks") {
            "cockpit_tasks"
        } else if short.ends_with("update_steps") {
            "update_steps"
        } else if short.ends_with("update_plan") {
            "update_plan"
        } else if short.ends_with("todowrite") || short.ends_with("todo_write") {
            "todowrite"
        } else if short.ends_with("taskcreate") || short.ends_with("task_create") {
            "taskcreate"
        } else if short.ends_with("taskupdate") || short.ends_with("task_update") {
            "taskupdate"
        } else if short.ends_with("task_boundary") {
            "task_boundary"
        } else {
            short
        };
        match normalized {
            "update_steps" => {
                let arr = input
                    .get("steps")
                    .or_else(|| input.get("tasks"))
                    .or_else(|| input.get("plan"))
                    .and_then(|v| v.as_array())?;
                let tasks: Vec<TaskNode> = arr
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, item)| Self::parse_node_value(item, format!("{}", ix + 1)))
                    .collect();
                if tasks.is_empty() {
                    return None;
                }
                let mut plan = TaskPlan { title: None, tasks };
                plan.normalize_and_enforce_order();
                Some((plan, true))
            }
            "cockpit_tasks" => {
                let action = input
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(action.as_str(), "get" | "list" | "delegate_status" | "delegates" | "delegate") {
                    return None;
                }
                let title = input
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                if let Some(arr) = input
                    .get("tasks")
                    .or_else(|| input.get("phases"))
                    .and_then(|v| v.as_array())
                {
                    let tasks: Vec<TaskNode> = arr
                        .iter()
                        .enumerate()
                        .filter_map(|(ix, item)| {
                            Self::parse_node_value(item, format!("{}", ix + 1))
                        })
                        .collect();
                    if tasks.is_empty() {
                        return None;
                    }
                    let mut plan = TaskPlan { title, tasks };
                    plan.normalize_and_enforce_order();
                    let replace = matches!(action.as_str(), "" | "set" | "replace");
                    return Some((plan, replace));
                }
                let mut node = Self::parse_node_value(input, String::new())?;
                if action == "complete" {
                    node.status = TaskStatus::Completed;
                }
                if node.title.is_empty() && node.id.is_empty() {
                    return None;
                }
                let mut plan = TaskPlan {
                    title: None,
                    tasks: vec![node],
                };
                plan.normalize_and_enforce_order();
                Some((plan, false))
            }
            "todowrite" | "todo_write" => {
                let arr = input
                    .get("todos")
                    .or_else(|| input.get("tasks"))
                    .and_then(|v| v.as_array())?;
                let tasks: Vec<TaskNode> = arr
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, item)| Self::parse_node_value(item, format!("{}", ix + 1)))
                    .collect();
                if tasks.is_empty() {
                    return None;
                }
                let mut plan = TaskPlan { title: None, tasks };
                plan.normalize_and_enforce_order();
                Some((plan, true))
            }
            "taskcreate" | "task_create" => {
                let node = Self::parse_node_value(input, String::new())?;
                if node.title.is_empty() {
                    return None;
                }
                Some((
                    TaskPlan {
                        title: None,
                        tasks: vec![node],
                    },
                    false,
                ))
            }
            "taskupdate" | "task_update" => {
                let node = Self::parse_node_value(input, String::new())?;
                if node.id.is_empty() && node.title.is_empty() {
                    return None;
                }
                Some((
                    TaskPlan {
                        title: None,
                        tasks: vec![node],
                    },
                    false,
                ))
            }
            "update_plan" => {
                let arr = input
                    .get("plan")
                    .or_else(|| input.get("steps"))
                    .and_then(|v| v.as_array())?;
                let tasks: Vec<TaskNode> = arr
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, item)| Self::parse_node_value(item, format!("{}", ix + 1)))
                    .collect();
                if tasks.is_empty() {
                    return None;
                }
                let title = input
                    .get("explanation")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.chars().count() <= 80)
                    .map(str::to_string);
                let mut plan = TaskPlan { title, tasks };
                plan.normalize_and_enforce_order();
                Some((plan, true))
            }
            "task_boundary" => {
                let title = input
                    .get("TaskName")
                    .or_else(|| input.get("task_name"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())?
                    .to_string();
                let active_label = input
                    .get("TaskStatus")
                    .or_else(|| input.get("task_status"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                let node = TaskNode {
                    id: Self::normalize_key(&title),
                    title,
                    status: TaskStatus::InProgress,
                    active_label,
                    blocked_by: Vec::new(),
                    children: Vec::new(),
                };
                Some((
                    TaskPlan {
                        title: None,
                        tasks: vec![node],
                    },
                    false,
                ))
            }
            _ => None,
        }
    }
}
