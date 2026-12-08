//! Resumen de contexto compacto de un `TaskPlan` y extractor de checklists Markdown.

use super::task_plan::{TaskNode, TaskPlan, TaskStatus};

impl TaskPlan {
    /// Construye un bloque compacto (~45–80 tokens) para alinear al agente con el plan vivo
    /// del hilo tras reiniciar o compactar la sesión.
    pub fn prompt_context_summary(&self, only_if_reopened: bool) -> Option<String> {
        if self.tasks.is_empty() {
            return None;
        }
        let reopened = self.reopened_labels();
        if only_if_reopened && reopened.is_empty() {
            return None;
        }
        let (done, total) = self.leaf_counts();
        if total == 0 || (done == total && reopened.is_empty()) {
            return None;
        }
        fn collect_pending(nodes: &[TaskNode], out: &mut Vec<String>) {
            for n in nodes {
                if n.children.is_empty() {
                    if matches!(n.status, TaskStatus::Pending | TaskStatus::Blocked) {
                        out.push(n.title.clone());
                    }
                } else {
                    collect_pending(&n.children, out);
                }
            }
        }
        let mut pending = Vec::new();
        collect_pending(&self.tasks, &mut pending);
        let active = self.active_task_label();
        let title = self
            .title
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or("Plan de acción");

        let mut lines = vec![format!("[Plan activo del chat: {title} ({done}/{total})]")];
        let has_parts = self.tasks.iter().any(|n| !n.children.is_empty());
        if has_parts {
            let parts_map: Vec<String> = self
                .tasks
                .iter()
                .take(8)
                .map(|part| {
                    let (pd, pt) = Self::node_leaf_counts(part);
                    let mark = match part.status {
                        TaskStatus::Completed => "x",
                        TaskStatus::InProgress | TaskStatus::Reopened => ">",
                        TaskStatus::Blocked => "!",
                        TaskStatus::Pending => " ",
                    };
                    format!("[{mark}] {} ({pd}/{pt})", part.title)
                })
                .collect();
            if !parts_map.is_empty() {
                lines.push(format!("PARTES: {}", parts_map.join(" | ")));
            }
        }
        if !reopened.is_empty() {
            let joined = reopened
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(" · ");
            lines.push(format!("REABIERTO: {joined}"));
        }
        if let Some(act) = active {
            lines.push(format!("EN CURSO: {act}"));
        }
        if !pending.is_empty() {
            let shown = pending
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(" · ");
            if pending.len() > 4 {
                lines.push(format!("PENDIENTES: {shown} (+{} más)", pending.len() - 4));
            } else {
                lines.push(format!("PENDIENTES: {shown}"));
            }
        }
        lines.push("(Tú decides si actualizas este plan, reabres pasos o creas uno nuevo con tu herramienta de pasos/tareas.)".into());
        Some(lines.join("\n"))
    }

    /// Extractor de respaldo para listas de verificación Markdown (`- [ ]` / `- [x]`) con
    /// sangría opcional para subfases anidadas y encabezados de sección (`## Parte 1: ...` /
    /// `### Fase 1: ...`) como grupos padre. Requiere al menos 2 casillas explícitas.
    pub fn from_markdown_checklists(markdown: &str) -> Option<Self> {
        let mut stack: Vec<(usize, TaskNode)> = Vec::new();
        let mut roots: Vec<TaskNode> = Vec::new();
        let mut current_section: Option<(String, Vec<TaskNode>)> = None;
        let mut plan_title: Option<String> = None;
        let mut count = 0usize;
        let mut in_fence = false;

        let flush_stack = |stack: &mut Vec<(usize, TaskNode)>,
                           target_roots: &mut Vec<TaskNode>,
                           target_indent: usize| {
            while let Some((top_indent, _)) = stack.last() {
                if *top_indent < target_indent {
                    break;
                }
                let (_, finished) = stack.pop().unwrap();
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    target_roots.push(finished);
                }
            }
        };

        let commit_section = |section: &mut Option<(String, Vec<TaskNode>)>,
                              roots: &mut Vec<TaskNode>| {
            if let Some((sec_title, children)) = section.take()
                && !children.is_empty()
            {
                roots.push(TaskNode {
                    id: String::new(),
                    title: sec_title,
                    status: TaskStatus::Pending,
                    active_label: None,
                    blocked_by: Vec::new(),
                    children,
                });
            }
        };

        for raw_line in markdown.lines() {
            let trimmed_start = raw_line.trim_start();
            if trimmed_start.starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            if let Some(h) = trimmed_start.strip_prefix("# ") {
                let t = h.trim().trim_matches('*').trim();
                if !t.is_empty() && plan_title.is_none() {
                    plan_title = Some(t.to_string());
                }
                continue;
            }
            if let Some(sec_heading) = extract_plan_section_heading(trimmed_start) {
                if let Some((_, ref mut sec_children)) = current_section {
                    flush_stack(&mut stack, sec_children, 0);
                } else {
                    flush_stack(&mut stack, &mut roots, 0);
                }
                commit_section(&mut current_section, &mut roots);
                current_section = Some((sec_heading, Vec::new()));
                continue;
            }
            let indent = raw_line.len() - trimmed_start.len();
            let rest = trimmed_start
                .strip_prefix("- ")
                .or_else(|| trimmed_start.strip_prefix("* "))
                .or_else(|| trimmed_start.strip_prefix("+ "));
            let Some(after_bullet) = rest else {
                continue;
            };
            let (status, label) = if let Some(t) = after_bullet
                .strip_prefix("[x] ")
                .or_else(|| after_bullet.strip_prefix("[X] "))
            {
                (TaskStatus::Completed, t.trim())
            } else if let Some(t) = after_bullet.strip_prefix("[ ] ") {
                (TaskStatus::Pending, t.trim())
            } else if let Some(t) = after_bullet
                .strip_prefix("[-] ")
                .or_else(|| after_bullet.strip_prefix("[~] "))
                .or_else(|| after_bullet.strip_prefix("[/] "))
            {
                (TaskStatus::InProgress, t.trim())
            } else {
                continue;
            };
            if label.is_empty() {
                continue;
            }
            count += 1;
            if let Some((_, ref mut sec_children)) = current_section {
                flush_stack(&mut stack, sec_children, indent);
            } else {
                flush_stack(&mut stack, &mut roots, indent);
            }
            stack.push((
                indent,
                TaskNode {
                    id: String::new(),
                    title: label.to_string(),
                    status,
                    active_label: None,
                    blocked_by: Vec::new(),
                    children: Vec::new(),
                },
            ));
        }
        if let Some((_, ref mut sec_children)) = current_section {
            flush_stack(&mut stack, sec_children, 0);
        } else {
            flush_stack(&mut stack, &mut roots, 0);
        }
        commit_section(&mut current_section, &mut roots);
        if count < 2 {
            return None;
        }
        let mut plan = TaskPlan {
            title: plan_title,
            tasks: roots,
        };
        plan.normalize_and_enforce_order();
        Some(plan)
    }
}

fn extract_plan_section_heading(trimmed: &str) -> Option<String> {
    let raw = if let Some(rest) = trimmed
        .strip_prefix("## ")
        .or_else(|| trimmed.strip_prefix("### "))
        .or_else(|| trimmed.strip_prefix("#### "))
    {
        rest.trim()
    } else if let Some(inner) = trimmed
        .strip_prefix("**")
        .and_then(|s| s.strip_suffix("**"))
    {
        let low = inner.trim().to_ascii_lowercase();
        if low.starts_with("parte ")
            || low.starts_with("part ")
            || low.starts_with("fase ")
            || low.starts_with("phase ")
            || low.starts_with("etapa ")
        {
            inner.trim()
        } else {
            return None;
        }
    } else {
        return None;
    };
    let clean = raw
        .trim_end_matches('#')
        .trim()
        .trim_matches('*')
        .trim();
    if clean.is_empty() || clean.chars().count() > 140 {
        return None;
    }
    Some(clean.to_string())
}
