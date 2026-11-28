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
    /// sangría opcional para subfases anidadas. Requiere al menos 2 casillas explícitas.
    pub fn from_markdown_checklists(markdown: &str) -> Option<Self> {
        let mut stack: Vec<(usize, TaskNode)> = Vec::new();
        let mut roots: Vec<TaskNode> = Vec::new();
        let mut count = 0usize;
        let mut in_fence = false;

        let flush = |stack: &mut Vec<(usize, TaskNode)>,
                     roots: &mut Vec<TaskNode>,
                     target_indent: usize| {
            while let Some((top_indent, _)) = stack.last() {
                if *top_indent < target_indent {
                    break;
                }
                let (_, finished) = stack.pop().unwrap();
                if let Some((_, parent)) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    roots.push(finished);
                }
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
            flush(&mut stack, &mut roots, indent);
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
        flush(&mut stack, &mut roots, 0);
        if count < 2 {
            return None;
        }
        let mut plan = TaskPlan {
            title: None,
            tasks: roots,
        };
        plan.normalize_and_enforce_order();
        Some(plan)
    }
}
