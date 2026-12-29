// cockpit-size: Las operaciones sobre tareas mantienen sincronizados el hilo, la selección del proyecto y el estado persistido.
use super::*;

/// Keep just the changed row. Never rewind a whole workspace or a later edit.
pub(in crate::app) struct TodoUndo {
    index: usize,
    before: Option<TodoItem>,
    after: Option<TodoItem>,
    reopened: Option<(ThreadId, Option<i64>)>,
}

impl TodoUndo {
    fn restore(self, todos: &mut Vec<TodoItem>) -> bool {
        if let Some(expected) = self.after {
            let Some(i) = todos.iter().position(|item| item == &expected) else {
                return false;
            };
            if let Some(original) = self.before {
                todos[i] = original;
            } else {
                todos.remove(i);
            }
        } else if let Some(original) = self.before {
            if todos.iter().any(|item| item.id == original.id) { return false; }
            todos.insert(self.index.min(todos.len()), original);
        }
        true
    }
}

impl AgentCockpitApp {
    fn remember_todo(&mut self, index: usize, before: Option<TodoItem>, after: Option<TodoItem>,
        reopened: Option<(ThreadId, Option<i64>)>, cx: &mut Context<Self>) {
        if before == after { return; }
        let expiry = cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(crate::app::updates::NOTICE_LIFETIME).await;
            let _ = weak.update(cx, |app, cx| {
                app.todo_undo = None;
                cx.notify();
            });
        });
        self.todo_undo = Some((TodoUndo { index, before, after, reopened }, expiry));
    }

    pub(in crate::app) fn render_todo_undo(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (change, _) = self.todo_undo.as_ref()?;
        let text = match (&change.before, &change.after) {
            (None, _) => crate::i18n::t("Task added", "Tarea añadida"),
            (_, None) => crate::i18n::t("Task deleted", "Tarea eliminada"),
            _ => crate::i18n::t("Task updated", "Tarea actualizada"),
        };
        let dark = cx.theme().is_dark();
        let pal = floating_palette(dark);
        Some(h_flex().id("task-notice").occlude().absolute().bottom(crate::readability::ui_px(18.)).right(crate::readability::ui_px(18.))
            .gap_2().pl_3().pr_1().py_1().text_xs().items_center()
            .rounded(crate::theme::radius::surface()).border_1().border_color(pal.border)
            .bg(pal.menu_bg).shadow(floating_card_shadow(dark, false))
            .child(text)
            .child(Button::new("undo-task").xsmall().primary()
                .label(crate::i18n::t("Undo", "Deshacer"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some((change, _)) = this.todo_undo.take() {
                        let reopened = change.reopened;
                        if change.restore(&mut this.todos) {
                            if let Some((tid, date)) = reopened
                                && this.active_thread != Some(tid)
                                && let Some(chat) = this.threads.iter_mut().find(|t| t.id == tid && !t.archived && !t.is_trashed() && t.active_run_id.is_none())
                            {
                                chat.archived = true;
                                chat.archived_at = date;
                            }
                            this.sync_tray_attention_badge();
                            this.save_workspace_snapshot();
                        }
                        cx.notify();
                    }
                })))
            .child(Button::new("dismiss-task-notice").xsmall().ghost().icon(LucideIconName::Close)
                .tooltip(crate::i18n::t("Dismiss", "Cerrar"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.todo_undo = None;
                    cx.notify();
                }))))
    }
}

impl AgentCockpitApp {
    /// Cuenta `(completadas, total)` de tareas vinculadas a un chat específico.
    pub(in crate::app) fn chat_todo_counts(&self, tid: ThreadId) -> (usize, usize) {
        chat_todo_progress(&self.todos, &tid.to_string())
    }

    /// Crea un ID único libre de colisiones para una tarea To-Do.
    fn next_todo_id(&self, now: i64) -> String {
        static TODO_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = TODO_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("todo-{now}-{}-{seq}", self.todos.len() + 1)
    }

    /// Crea una tarea en la lista To-Do y opcionalmente crea y vincula un chat para ella
    /// (o la vincula al chat seleccionado en `todo_selected_chat`).
    pub(in crate::app) fn add_todo_item(
        &mut self,
        create_linked_chat: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.todo_title_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let title: String = raw.chars().take(140).collect();
        let selected_chat = if create_linked_chat {
            None
        } else {
            self.todo_selected_chat.filter(|tid| {
                self.threads
                    .iter()
                    .any(|t| t.id == *tid && !t.is_trashed() && !t.is_assistant_bot)
            })
        };
        let target_dir = if let Some(tid) = selected_chat {
            self.threads
                .iter()
                .find(|t| t.id == tid)
                .filter(|t| !is_general_chat_dir(&t.working_dir))
                .map(|t| t.working_dir.clone())
        } else {
            self.todo_selected_project.clone().or_else(|| {
                if !is_general_chat_dir(&self.working_dir) {
                    Some(self.working_dir.clone())
                } else {
                    None
                }
            })
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let linked_thread_id = if create_linked_chat {
            let dir = target_dir.clone().unwrap_or_else(general_chat_dir);
            let m = self.current_model();
            let tid = ThreadId::new();
            let mut th = ChatThread::blank(tid, title.clone(), dir.clone(), m.kind, m.label);
            th.permission_profile = self.access;
            self.threads.insert(0, th);
            if !is_general_chat_dir(&dir) {
                self.ensure_project_open(&dir);
            }
            Some(tid.to_string())
        } else if let Some(tid) = selected_chat {
            // Añadir una nueva subtarea a un chat ya archivado lo reabre automáticamente.
            if let Some(t) = self.threads.iter_mut().find(|t| t.id == tid && t.archived) {
                t.archived = false;
                t.archived_at = None;
            }
            self.chat_tasks_collapsed.remove(&tid);
            Some(tid.to_string())
        } else {
            None
        };
        let item = orchestrator_runtime::workspace_state::TodoItem {
            id: self.next_todo_id(now),
            title,
            project_dir: target_dir.map(|p| p.display().to_string()),
            thread_id: linked_thread_id,
            completed: false,
            created_at: now,
            completed_at: None,
        };
        self.remember_todo(self.todos.len(), None, Some(item.clone()), None, cx);
        self.todos.push(item);
        self.todo_title_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Agrega una tarea directamente desde el Project Hub activo (a nivel de proyecto o como
    /// subtarea del chat seleccionado en `project_hub_todo_target_chat`).
    pub(in crate::app) fn add_todo_from_project_hub(
        &mut self,
        create_linked_chat: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let raw = self.project_hub_todo_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let title: String = raw.chars().take(140).collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let target_chat = if create_linked_chat {
            None
        } else {
            self.project_hub_todo_target_chat.filter(|tid| {
                self.threads
                    .iter()
                    .any(|t| t.id == *tid && !t.is_trashed() && !t.is_assistant_bot)
            })
        };
        let linked_thread_id = if create_linked_chat {
            let m = self.current_model();
            let tid = ThreadId::new();
            let mut th = ChatThread::blank(tid, title.clone(), dir.clone(), m.kind, m.label);
            th.permission_profile = self.access;
            self.threads.insert(0, th);
            if !is_general_chat_dir(&dir) {
                self.ensure_project_open(&dir);
            }
            Some(tid.to_string())
        } else if let Some(tid) = target_chat {
            if let Some(t) = self.threads.iter_mut().find(|t| t.id == tid && t.archived) {
                t.archived = false;
                t.archived_at = None;
            }
            self.chat_tasks_collapsed.remove(&tid);
            Some(tid.to_string())
        } else {
            None
        };
        let item = orchestrator_runtime::workspace_state::TodoItem {
            id: self.next_todo_id(now),
            title,
            project_dir: (!is_general_chat_dir(&dir)).then(|| dir.display().to_string()),
            thread_id: linked_thread_id,
            completed: false,
            created_at: now,
            completed_at: None,
        };
        self.remember_todo(self.todos.len(), None, Some(item.clone()), None, cx);
        self.todos.push(item);
        self.project_hub_todo_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Agrega una subtarea directamente al chat activo desde la barra de tareas del chat.
    pub(in crate::app) fn add_todo_for_active_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tid) = self.active_thread else {
            return;
        };
        let Some((dir, is_bot)) = self
            .threads
            .iter()
            .find(|t| t.id == tid && !t.is_trashed())
            .map(|t| (t.working_dir.clone(), t.is_assistant_bot))
        else {
            return;
        };
        if is_bot {
            return;
        }
        let raw = self.chat_todo_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let title: String = raw.chars().take(140).collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == tid && t.archived) {
            t.archived = false;
            t.archived_at = None;
        }
        let item = orchestrator_runtime::workspace_state::TodoItem {
            id: self.next_todo_id(now),
            title,
            project_dir: (!is_general_chat_dir(&dir)).then(|| dir.display().to_string()),
            thread_id: Some(tid.to_string()),
            completed: false,
            created_at: now,
            completed_at: None,
        };
        self.remember_todo(self.todos.len(), None, Some(item.clone()), None, cx);
        self.todos.push(item);
        self.chat_tasks_collapsed.remove(&tid);
        self.chat_tasks_force_open.insert(tid);
        self.chat_todo_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Marca una tarea o subtarea como completada/pendiente.
    /// - Nunca archiva prematuramente un chat con otras subtareas pendientes ni cierra el chat en uso.
    /// - Si desmarcas una subtarea de un chat ya archivado, lo reabre automáticamente.
    pub(in crate::app) fn toggle_todo_completed(&mut self, todo_id: &str, cx: &mut Context<Self>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let Some(index) = self.todos.iter().position(|t| t.id == todo_id) else { return; };
        let original = self.todos[index].clone();
        let mut reopened = None;
        let (next_completed, linked_tid_str) =
            if let Some(item) = self.todos.iter_mut().find(|i| i.id == todo_id) {
                item.completed = !item.completed;
                item.completed_at = if item.completed { Some(now) } else { None };
                (item.completed, item.thread_id.clone())
            } else {
                return;
            };
        // Si se desmarca una subtarea de un chat ya completado/archivado, reabrir el chat.
        if !next_completed
            && let Some(tid_s) = linked_tid_str
            && let Some(t) = self
                .threads
                .iter_mut()
                .find(|t| !t.is_trashed() && t.id.to_string() == tid_s && t.archived)
        {
            reopened = Some((t.id, t.archived_at));
            t.archived = false;
            t.archived_at = None;
        }
        if next_completed {
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::ItemComplete,
            );
        }
        self.remember_todo(index, Some(original), Some(self.todos[index].clone()), reopened, cx);
        self.sync_tray_attention_badge();
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Completa y archiva un chat una vez que todas sus subtareas están completadas.
    /// Si estabas viendo ese chat, vuelve suavemente a su Project Hub (o al siguiente chat activo).
    pub(in crate::app) fn complete_chat_from_todos(
        &mut self,
        tid: ThreadId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (done, total) = self.chat_todo_counts(tid);
        if total > 0 && done < total {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let Some(proj_dir) = self.threads.iter_mut().find(|t| t.id == tid).map(|t| {
            t.archived = true;
            t.archived_at = Some(now);
            t.pinned = false;
            t.needs_attention = None;
            t.working_dir.clone()
        }) else {
            return;
        };
        if self.active_thread == Some(tid) {
            if !is_general_chat_dir(&proj_dir) {
                self.active_thread = None;
                self.open_project_hub(proj_dir, window, cx);
            } else {
                self.active_thread = self
                    .threads
                    .iter()
                    .find(|x| x.id != tid && !x.archived && !x.is_trashed() && !x.is_assistant_bot)
                    .map(|x| x.id);
            }
        }
        self.sync_tray_attention_badge();
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Reabre (desarchiva) un chat previamente completado desde la vista de tareas.
    pub(in crate::app) fn reopen_chat_from_todos(&mut self, tid: ThreadId, cx: &mut Context<Self>) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == tid && !t.is_trashed()) {
            t.archived = false;
            t.archived_at = None;
        }
        self.sync_tray_attention_badge();
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Vincula un chat existente a una tarea de la lista To-Do.
    pub(in crate::app) fn link_chat_to_todo(
        &mut self,
        todo_id: &str,
        thread_id: Option<ThreadId>,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.todos.iter().position(|t| t.id == todo_id) else { return; };
        let original = self.todos[index].clone();
        {
            let item = &mut self.todos[index];
            item.thread_id = thread_id.map(|id| id.to_string());
            if let Some(tid) = thread_id
                && let Some(t) = self.threads.iter().find(|t| t.id == tid)
                && !is_general_chat_dir(&t.working_dir)
            {
                item.project_dir = Some(t.working_dir.display().to_string());
            }
        }
        self.remember_todo(index, Some(original), Some(self.todos[index].clone()), None, cx);
        self.todo_link_picker_for = None;
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Crea un chat nuevo para una tarea To-Do existente, lo vincula y lo abre.
    pub(in crate::app) fn create_chat_for_todo(
        &mut self,
        todo_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((title, proj_dir)) = self
            .todos
            .iter()
            .find(|i| i.id == todo_id)
            .map(|i| (i.title.clone(), i.project_dir.clone()))
        else {
            return;
        };
        let dir = proj_dir
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| usable_working_dir(p))
            .unwrap_or_else(general_chat_dir);
        let m = self.current_model();
        let tid = ThreadId::new();
        let mut th = ChatThread::blank(tid, title, dir.clone(), m.kind, m.label);
        th.permission_profile = self.access;
        self.threads.insert(0, th);
        if !is_general_chat_dir(&dir) {
            self.ensure_project_open(&dir);
        }
        let Some(index) = self.todos.iter().position(|t| t.id == todo_id) else { return; };
        let original = self.todos[index].clone();
        {
            let item = &mut self.todos[index];
            item.thread_id = Some(tid.to_string());
            item.completed = false;
            item.completed_at = None;
        }
        self.remember_todo(index, Some(original), Some(self.todos[index].clone()), None, cx);
        self.todo_link_picker_for = None;
        self.active_modal = None;
        self.switch_to_thread(tid, window, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Elimina una tarea de la lista To-Do.
    pub(in crate::app) fn delete_todo_item(&mut self, todo_id: &str, cx: &mut Context<Self>) {
        let Some(index) = self.todos.iter().position(|t| t.id == todo_id) else { return; };
        let original = self.todos.remove(index);
        self.remember_todo(index, Some(original), None, None, cx);
        self.sync_tray_attention_badge();
        if self.todo_link_picker_for.as_deref() == Some(todo_id) {
            self.todo_link_picker_for = None;
        }
        self.save_workspace_snapshot();
        cx.notify();
    }
}

/// Calcula `(completadas, total)` de subtareas vinculadas a un `thread_id`.
pub(in crate::app) fn chat_todo_progress(
    todos: &[orchestrator_runtime::workspace_state::TodoItem],
    thread_id_str: &str,
) -> (usize, usize) {
    let mut done = 0usize;
    let mut total = 0usize;
    for item in todos {
        if item.thread_id.as_deref() == Some(thread_id_str) {
            total += 1;
            if item.completed {
                done += 1;
            }
        }
    }
    (done, total)
}

/// Determina si una tarea pertenece a un proyecto (por `project_dir` o por el `working_dir` de su chat vinculado).
pub(in crate::app) fn todo_belongs_to_project(
    item: &orchestrator_runtime::workspace_state::TodoItem,
    threads: &[ChatThread],
    project_dir: &Path,
) -> bool {
    if item
        .project_dir
        .as_deref()
        .is_some_and(|p| Path::new(p) == project_dir)
    {
        return true;
    }
    if let Some(tid_s) = item.thread_id.as_deref() {
        return threads
            .iter()
            .any(|t| !t.is_trashed() && t.id.to_string() == tid_s && t.working_dir == project_dir);
    }
    false
}

/// Devuelve `true` solo si el chat tiene al menos una subtarea y TODAS están completadas.
pub(in crate::app) fn can_complete_chat_from_todos(
    todos: &[orchestrator_runtime::workspace_state::TodoItem],
    thread_id_str: &str,
) -> bool {
    let (done, total) = chat_todo_progress(todos, thread_id_str);
    total > 0 && done == total
}

#[cfg(test)]
mod todo_logic_tests {
    use super::*;
    use orchestrator_runtime::workspace_state::TodoItem;

    #[test]
    fn undo_task_preserves_position_and_rejects_later_edits() {
        let first = mk_todo("first", None, None, false);
        let last = mk_todo("last", None, None, true);
        let original = mk_todo("middle", Some("proj"), Some("chat"), true);
        let mut tasks = vec![first.clone(), last.clone()];
        let deleted = || TodoUndo { index: 1, before: Some(original.clone()), after: None, reopened: None };
        assert!(deleted().restore(&mut tasks));
        assert_eq!(tasks, vec![first, original.clone(), last]);
        assert!(!deleted().restore(&mut tasks));
        let mut changed = original.clone();
        changed.completed = false;
        let edited = || TodoUndo { index: 1, before: Some(original.clone()), after: Some(changed.clone()), reopened: None };
        assert!(!edited().restore(&mut tasks));
        tasks[1] = changed.clone();
        assert!(edited().restore(&mut tasks));
        assert_eq!(tasks[1], original);
        assert!(TodoUndo { index: 1, before: None, after: Some(original), reopened: None }.restore(&mut tasks));
        assert_eq!(tasks.len(), 2);
    }

    fn mk_todo(id: &str, proj: Option<&str>, tid: Option<&str>, completed: bool) -> TodoItem {
        TodoItem {
            id: id.into(),
            title: id.into(),
            project_dir: proj.map(String::from),
            thread_id: tid.map(String::from),
            completed,
            created_at: 1,
            completed_at: completed.then_some(2),
        }
    }

    #[test]
    fn chat_completion_unlocks_only_when_all_subtasks_are_done() {
        let todos = vec![
            mk_todo("t1", Some("/work/app"), Some("chat-1"), true),
            mk_todo("t2", Some("/work/app"), Some("chat-1"), false),
            mk_todo("t3", Some("/work/app"), Some("chat-2"), true),
        ];
        assert_eq!(chat_todo_progress(&todos, "chat-1"), (1, 2));
        assert!(!can_complete_chat_from_todos(&todos, "chat-1"));
        assert_eq!(chat_todo_progress(&todos, "chat-2"), (1, 1));
        assert!(can_complete_chat_from_todos(&todos, "chat-2"));
        assert!(!can_complete_chat_from_todos(&todos, "chat-empty"));

        let mut all_done = todos.clone();
        all_done[1].completed = true;
        assert_eq!(chat_todo_progress(&all_done, "chat-1"), (2, 2));
        assert!(can_complete_chat_from_todos(&all_done, "chat-1"));
    }

    #[test]
    fn project_matching_includes_linked_chat_working_dir() {
        let tid = ThreadId::new();
        let tid_s = tid.to_string();
        let dir = PathBuf::from("/work/my-project");
        let thread = ChatThread::blank(
            tid,
            "Build auth".into(),
            dir.clone(),
            AgentKind::ClaudeCode,
            "Claude".into(),
        );
        let threads = vec![thread];
        let direct = mk_todo("t1", Some("/work/my-project"), None, false);
        let via_chat = mk_todo("t2", None, Some(&tid_s), false);
        let other = mk_todo("t3", Some("/work/other"), None, false);

        assert!(todo_belongs_to_project(&direct, &threads, &dir));
        assert!(todo_belongs_to_project(&via_chat, &threads, &dir));
        assert!(!todo_belongs_to_project(&other, &threads, &dir));
    }

    #[test]
    fn reorder_thread_in_vec_moves_up_and_down_cleanly() {
        let dir = PathBuf::from("/work/proj");
        let a = ThreadId::new();
        let b = ThreadId::new();
        let c = ThreadId::new();
        let mut threads = vec![
            ChatThread::blank(a, "A".into(), dir.clone(), AgentKind::ClaudeCode, "Claude".into()),
            ChatThread::blank(b, "B".into(), dir.clone(), AgentKind::ClaudeCode, "Claude".into()),
            ChatThread::blank(c, "C".into(), dir, AgentKind::ClaudeCode, "Claude".into()),
        ];

        assert!(!reorder_thread_in_vec(&mut threads, a, a));
        // Drag C onto A -> C moves above A: [C, A, B]
        assert!(reorder_thread_in_vec(&mut threads, c, a));
        let ids: Vec<ThreadId> = threads.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![c, a, b]);

        // Drag C onto B -> C moves to B's slot (bottom): [A, B, C]
        assert!(reorder_thread_in_vec(&mut threads, c, b));
        let ids: Vec<ThreadId> = threads.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![a, b, c]);
    }
}
