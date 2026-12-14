//! Modelo jerárquico de planes de tareas por turno (`TaskPlan`, `TaskNode`, `TaskStatus`).

use serde::{Deserialize, Serialize};

/// Estado del ciclo de vida de una tarea o fase dentro de un [`TaskPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
    Blocked,
    /// Desmarcada o reabierta manualmente por el usuario tras haberse completado.
    Reopened,
}

impl TaskStatus {
    /// Normaliza cadenas libres de distintos CLIs en un [`TaskStatus`] canónico.
    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "completed" | "complete" | "done" | "finished" | "checked" | "passed" | "skipped"
            | "x" => Self::Completed,
            "in_progress" | "in-progress" | "inprogress" | "active" | "working" | "running"
            | "doing" | "current" => Self::InProgress,
            "blocked" | "failed" | "error" | "cancelled" | "canceled" => Self::Blocked,
            "reopened" | "reopen" | "redo" | "fix" => Self::Reopened,
            _ => Self::Pending,
        }
    }
}

/// Nodo recursivo de tarea o fase con soporte para subfases anidadas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskNode {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub status: TaskStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TaskNode>,
}

/// Lista estructurada de fases y tareas con progresión ordenada por turno.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub tasks: Vec<TaskNode>,
}

impl TaskPlan {
    /// Indica si el plan no contiene ninguna tarea.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Cuenta `(completadas, total)` de tareas hoja a cualquier profundidad.
    pub fn leaf_counts(&self) -> (usize, usize) {
        Self::slice_leaf_counts(&self.tasks)
    }

    /// Cuenta `(completadas, total)` de tareas hoja bajo un nodo específico.
    pub fn node_leaf_counts(node: &TaskNode) -> (usize, usize) {
        if node.children.is_empty() {
            let done = usize::from(node.status == TaskStatus::Completed);
            (done, 1)
        } else {
            Self::slice_leaf_counts(&node.children)
        }
    }

    fn slice_leaf_counts(nodes: &[TaskNode]) -> (usize, usize) {
        nodes.iter().fold((0, 0), |(acc_d, acc_t), n| {
            let (d, t) = Self::node_leaf_counts(n);
            (acc_d + d, acc_t + t)
        })
    }

    /// Devuelve `(task_id, dependencias_pendientes)` para tareas no completadas con bloqueadores activos.
    pub fn unresolved_blockers(&self) -> Vec<(String, Vec<String>)> {
        let mut completed = std::collections::HashSet::new();
        fn collect_done(nodes: &[TaskNode], out: &mut std::collections::HashSet<String>) {
            for n in nodes {
                if n.status == TaskStatus::Completed {
                    out.insert(n.id.clone());
                }
                collect_done(&n.children, out);
            }
        }
        fn collect_blocked(
            nodes: &[TaskNode],
            done: &std::collections::HashSet<String>,
            out: &mut Vec<(String, Vec<String>)>,
        ) {
            for n in nodes {
                if n.status != TaskStatus::Completed && !n.blocked_by.is_empty() {
                    let missing: Vec<String> = n
                        .blocked_by
                        .iter()
                        .filter(|dep| !done.contains(*dep))
                        .cloned()
                        .collect();
                    if !missing.is_empty() {
                        out.push((n.id.clone(), missing));
                    }
                }
                collect_blocked(&n.children, done, out);
            }
        }
        collect_done(&self.tasks, &mut completed);
        let mut out = Vec::new();
        collect_blocked(&self.tasks, &completed, &mut out);
        out
    }

    /// Devuelve la etiqueta de la tarea hoja actualmente en curso (`InProgress`), si existe.
    pub fn active_task_label(&self) -> Option<String> {
        fn find_active(nodes: &[TaskNode]) -> Option<String> {
            for n in nodes {
                if !n.children.is_empty()
                    && let Some(inner) = find_active(&n.children)
                {
                    return Some(inner);
                }
                if n.status == TaskStatus::InProgress {
                    return Some(
                        n.active_label
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| n.title.clone()),
                    );
                }
            }
            None
        }
        find_active(&self.tasks)
    }

    /// Devuelve el ID de la tarea hoja actualmente en curso (`InProgress`), si existe.
    pub fn active_task_id(&self) -> Option<String> {
        fn find_active_id(nodes: &[TaskNode]) -> Option<String> {
            for n in nodes {
                if !n.children.is_empty()
                    && let Some(inner) = find_active_id(&n.children)
                {
                    return Some(inner);
                }
                if n.children.is_empty() && n.status == TaskStatus::InProgress {
                    return Some(n.id.clone());
                }
            }
            None
        }
        find_active_id(&self.tasks)
    }

    /// Cuenta las tareas hoja que aún no están completadas (`Pending`, `InProgress`, `Reopened`, `Blocked`).
    pub fn remaining_pending_count(&self) -> usize {
        let (done, total) = self.leaf_counts();
        total.saturating_sub(done)
    }

    /// Resuelve un ID o título al ID canónico del nodo dentro del plan.
    pub fn resolve_task_id(&self, target_id_or_title: &str) -> Option<String> {
        let needle = Self::normalize_key(target_id_or_title);
        if needle.is_empty() {
            return None;
        }
        fn find_by_id(nodes: &[TaskNode], needle: &str) -> Option<String> {
            for n in nodes {
                if n.id.trim().eq_ignore_ascii_case(needle) {
                    return Some(n.id.clone());
                }
                if let Some(found) = find_by_id(&n.children, needle) {
                    return Some(found);
                }
            }
            None
        }
        fn find_by_title(nodes: &[TaskNode], needle: &str) -> Option<String> {
            for n in nodes {
                if n.title.trim().eq_ignore_ascii_case(needle) {
                    return Some(n.id.clone());
                }
                if let Some(found) = find_by_title(&n.children, needle) {
                    return Some(found);
                }
            }
            None
        }
        find_by_id(&self.tasks, &needle).or_else(|| find_by_title(&self.tasks, &needle))
    }

    /// Asigna IDs jerárquicos estables, propaga estados de hijos hacia padres y asegura
    /// una sola hermana `InProgress` por nivel sin perder elementos pendientes.
    pub fn normalize_and_enforce_order(&mut self) {
        fn normalize_list(nodes: &mut [TaskNode], prefix: &str) {
            let mut seen_active = false;
            for (ix, node) in nodes.iter_mut().enumerate() {
                let fallback_id = if prefix.is_empty() {
                    format!("{}", ix + 1)
                } else {
                    format!("{prefix}.{}", ix + 1)
                };
                if node.id.trim().is_empty() {
                    node.id = fallback_id;
                }
                if !node.children.is_empty() {
                    let child_prefix = node.id.clone();
                    normalize_list(&mut node.children, &child_prefix);
                    let all_done = node
                        .children
                        .iter()
                        .all(|c| c.status == TaskStatus::Completed);
                    let any_active = node
                        .children
                        .iter()
                        .any(|c| c.status == TaskStatus::InProgress);
                    let any_done = node
                        .children
                        .iter()
                        .any(|c| c.status == TaskStatus::Completed);
                    let any_pending = node
                        .children
                        .iter()
                        .any(|c| matches!(c.status, TaskStatus::Pending | TaskStatus::Reopened));
                    let any_reopened = node
                        .children
                        .iter()
                        .any(|c| c.status == TaskStatus::Reopened);
                    let any_blocked = node
                        .children
                        .iter()
                        .any(|c| c.status == TaskStatus::Blocked);
                    node.status = if all_done {
                        TaskStatus::Completed
                    } else if any_active || any_reopened || (any_done && any_pending) {
                        TaskStatus::InProgress
                    } else if any_blocked {
                        TaskStatus::Blocked
                    } else {
                        TaskStatus::Pending
                    };
                }
                if node.status == TaskStatus::InProgress {
                    if seen_active {
                        node.status = TaskStatus::Pending;
                    } else {
                        seen_active = true;
                    }
                }
            }
        }
        normalize_list(&mut self.tasks, "");
    }

    /// Fusiona una actualización entrante sin borrar planes existentes con entradas vacías.
    pub fn merge_update(&mut self, incoming: TaskPlan, replace: bool) {
        if let Some(title) = incoming.title.filter(|t| !t.trim().is_empty()) {
            self.title = Some(title);
        }
        if incoming.tasks.is_empty() {
            return;
        }
        if replace {
            self.tasks = incoming.tasks;
        } else {
            Self::merge_nodes(&mut self.tasks, incoming.tasks);
        }
        self.normalize_and_enforce_order();
    }

    pub(super) fn normalize_key(s: &str) -> String {
        s.trim().to_ascii_lowercase()
    }

    fn find_id_mut<'a>(nodes: &'a mut [TaskNode], id: &str) -> Option<&'a mut TaskNode> {
        for node in nodes {
            if node.id.trim().eq_ignore_ascii_case(id) {
                return Some(node);
            }
            if let Some(found) = Self::find_id_mut(&mut node.children, id) {
                return Some(found);
            }
        }
        None
    }

    pub fn contains_id(&self, id: &str) -> bool {
        fn contains(nodes: &[TaskNode], id: &str) -> bool {
            nodes.iter().any(|n| n.id.trim().eq_ignore_ascii_case(id) || contains(&n.children, id))
        }
        !id.trim().is_empty() && contains(&self.tasks, id.trim())
    }

    fn merge_nodes(existing: &mut Vec<TaskNode>, incoming: Vec<TaskNode>) {
        for inc in incoming {
            let inc_id = Self::normalize_key(&inc.id);
            let inc_title = Self::normalize_key(&inc.title);
            // Direct tool updates carry the leaf ID, without its parent chain.
            // A repeated label elsewhere must never redirect an explicit ID.
            let slot = if inc_id.is_empty() {
                existing.iter_mut().find(|e| !inc_title.is_empty() && Self::normalize_key(&e.title) == inc_title)
            } else {
                Self::find_id_mut(existing, &inc_id)
            };
            if let Some(slot) = slot {
                if !inc.title.trim().is_empty() {
                    slot.title = inc.title;
                }
                slot.status = inc.status;
                if inc.active_label.is_some() {
                    slot.active_label = inc.active_label;
                }
                if !inc.children.is_empty() {
                    Self::merge_nodes(&mut slot.children, inc.children);
                }
            } else if !inc_title.is_empty() {
                existing.push(inc);
            }
        }
    }

    /// Inserta o actualiza una tarea bajo un `parent_id` opcional (para fases anidadas).
    pub fn upsert_child(&mut self, parent_id: Option<&str>, node: TaskNode) {
        fn find_parent<'a>(nodes: &'a mut [TaskNode], pid: &str) -> Option<&'a mut TaskNode> {
            let needle = TaskPlan::normalize_key(pid);
            for n in nodes.iter_mut() {
                if TaskPlan::normalize_key(&n.id) == needle
                    || TaskPlan::normalize_key(&n.title) == needle
                {
                    return Some(n);
                }
                if let Some(found) = find_parent(&mut n.children, pid) {
                    return Some(found);
                }
            }
            None
        }
        if let Some(pid) = parent_id.map(str::trim).filter(|s| !s.is_empty())
            && let Some(parent) = find_parent(&mut self.tasks, pid)
        {
            Self::merge_nodes(&mut parent.children, vec![node]);
        } else {
            Self::merge_nodes(&mut self.tasks, vec![node]);
        }
        self.normalize_and_enforce_order();
    }

    /// Marca la tarea coincidente como `Completed` y avanza la siguiente `Pending` (o `Reopened`)
    /// sin dependencias pendientes (`blocked_by`) a `InProgress`.
    pub fn complete_and_advance(&mut self, target_id_or_title: &str) -> bool {
        let needle = Self::normalize_key(target_id_or_title);
        if needle.is_empty() {
            return false;
        }
        fn mark_all_done(node: &mut TaskNode) {
            node.status = TaskStatus::Completed;
            for c in &mut node.children {
                mark_all_done(c);
            }
        }
        fn by_title<'a>(nodes: &'a mut [TaskNode], needle: &str) -> Option<&'a mut TaskNode> {
            for node in nodes {
                if node.title.trim().eq_ignore_ascii_case(needle) {
                    return Some(node);
                }
                if let Some(found) = by_title(&mut node.children, needle) {
                    return Some(found);
                }
            }
            None
        }
        fn has_active_leaf(nodes: &[TaskNode]) -> bool {
            nodes.iter().any(|n| {
                if !n.children.is_empty() {
                    has_active_leaf(&n.children)
                } else {
                    n.status == TaskStatus::InProgress
                }
            })
        }
        fn collect_completed_ids(nodes: &[TaskNode], out: &mut std::collections::HashSet<String>) {
            for n in nodes {
                if n.status == TaskStatus::Completed {
                    out.insert(TaskPlan::normalize_key(&n.id));
                }
                collect_completed_ids(&n.children, out);
            }
        }
        fn is_unblocked(node: &TaskNode, completed: &std::collections::HashSet<String>) -> bool {
            node.blocked_by
                .iter()
                .all(|dep| completed.contains(&TaskPlan::normalize_key(dep)))
        }
        fn promote_first_unblocked_pending(
            nodes: &mut [TaskNode],
            completed: &std::collections::HashSet<String>,
        ) -> bool {
            for n in nodes.iter_mut() {
                if !is_unblocked(n, completed) {
                    continue;
                }
                if !n.children.is_empty() {
                    if promote_first_unblocked_pending(&mut n.children, completed) {
                        return true;
                    }
                } else if matches!(n.status, TaskStatus::Pending | TaskStatus::Reopened) {
                    n.status = TaskStatus::InProgress;
                    return true;
                }
            }
            false
        }
        let target = if self.contains_id(&needle) {
            Self::find_id_mut(&mut self.tasks, &needle)
        } else {
            by_title(&mut self.tasks, &needle)
        };
        let Some(target) = target else { return false };
        mark_all_done(target);
        self.normalize_and_enforce_order();
        if !has_active_leaf(&self.tasks) {
            let mut completed = std::collections::HashSet::new();
            collect_completed_ids(&self.tasks, &mut completed);
            promote_first_unblocked_pending(&mut self.tasks, &completed);
            self.normalize_and_enforce_order();
        }
        true
    }

    /// Alterna una tarea hoja al hacer clic el usuario (`Completed` -> `Reopened`, otro -> `Completed`).
    pub fn toggle_task(&mut self, target_id: &str) -> bool {
        let needle = Self::normalize_key(target_id);
        fn toggle_in(nodes: &mut [TaskNode], needle: &str) -> bool {
            for n in nodes.iter_mut() {
                if TaskPlan::normalize_key(&n.id) == needle {
                    if n.children.is_empty() {
                        n.status = if n.status == TaskStatus::Completed {
                            TaskStatus::Reopened
                        } else {
                            TaskStatus::Completed
                        };
                        return true;
                    }
                    return false;
                }
                if toggle_in(&mut n.children, needle) {
                    return true;
                }
            }
            false
        }
        if toggle_in(&mut self.tasks, &needle) {
            self.normalize_and_enforce_order();
            true
        } else {
            false
        }
    }

    /// Devuelve los títulos de todas las tareas hoja reabiertas manualmente por el usuario.
    pub fn reopened_labels(&self) -> Vec<String> {
        fn collect(nodes: &[TaskNode], out: &mut Vec<String>) {
            for n in nodes {
                if n.children.is_empty() {
                    if n.status == TaskStatus::Reopened {
                        out.push(n.title.clone());
                    }
                } else {
                    collect(&n.children, out);
                }
            }
        }
        let mut out = Vec::new();
        collect(&self.tasks, &mut out);
        out
    }
}
