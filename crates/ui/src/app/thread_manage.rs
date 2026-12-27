//! Gestión de hilos (renombrar, fijar, borrar, detener), autocompletado e importación.

use super::*;
use crate::app::state::PredictionIndexKey;

use orchestrator_runtime::workspace_state::TodoItem;

fn mention_at_cursor(mut text: String, cursor: usize) -> (String, usize) {
    let mut at = cursor.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    if extract_trigger_at_cursor(&text, at, '@').is_some() {
        return (text, at);
    }
    let token = if at == 0 || text[..at].ends_with(char::is_whitespace) { "@" } else { " @" };
    text.insert_str(at, token);
    (text, at + token.len())
}

#[test]
fn mention_keeps_the_draft_and_opens_at_the_caret() {
    for (draft, offset, expected) in [
        ("", 0, "@"),
        ("hola mundo", 4, "hola @ mundo"),
        ("sí ", 4, "sí @"),
        ("a @src", 6, "a @src"),
    ] {
        let (next, caret) = mention_at_cursor(draft.into(), offset);
        assert_eq!(next, expected);
        assert!(extract_trigger_at_cursor(&next, caret, '@').is_some());
    }
}

/// Keep just the changed row. Never rewind a whole workspace or a later edit.
pub(super) struct TodoUndo {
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
            cx.background_executor().timer(super::updates::NOTICE_LIFETIME).await;
            let _ = weak.update(cx, |app, cx| {
                app.todo_undo = None;
                cx.notify();
            });
        });
        self.todo_undo = Some((TodoUndo { index, before, after, reopened }, expiry));
    }

    pub(super) fn render_todo_undo(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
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


    pub(in crate::app) fn start_rename_thread(
        &mut self,
        thread_id: ThreadId,
        section: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(title) = self.threads.iter().find(|t| t.id == thread_id).map(|t| t.title.clone()) else {
            return;
        };
        self.renaming_thread = Some((thread_id, section));
        self.rename_thread_input.update(cx, |input, cx| {
            input.set_value(title, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(in crate::app) fn commit_rename_thread(&mut self, cx: &mut Context<Self>) {
        let Some((tid, _)) = self.renaming_thread.take() else {
            return;
        };
        let raw = self.rename_thread_input.read(cx).value().trim().to_string();
        if !raw.is_empty()
            && let Some(t) = self.threads.iter_mut().find(|t| t.id == tid)
        {
            t.title = raw.chars().take(80).collect();
            self.save_workspace_snapshot();
        }
        cx.notify();
    }

    pub(in crate::app) fn cancel_rename_thread(&mut self, cx: &mut Context<Self>) {
        if self.renaming_thread.take().is_some() {
            cx.notify();
        }
    }

    pub(in crate::app) fn toggle_pin_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.pinned = !t.pinned;
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    /// Drops cached GPUI `TextViewState` (`markdown_state`) on all turns of an inactive thread
    /// so background/previously viewed threads don't retain hundreds of MB of text layout trees.
    pub(in crate::app) fn evict_thread_markdown_state(&mut self, tid: ThreadId) {
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
            for turn in &mut th.turns {
                turn.evict_heavy_ui_state();
            }
        }
    }

    pub(in crate::app) fn toggle_archive_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut now_archived = None;
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.archived = !t.archived;
            now_archived = Some(t.archived);
            if t.archived {
                t.archived_at = Some(now);
                t.pinned = false;
                t.needs_attention = None;
            } else {
                t.archived_at = None;
            }
        }
        let Some(archived) = now_archived else {
            return;
        };
        let tid_str = thread_id.to_string();
        for todo in &mut self.todos {
            if todo.thread_id.as_deref() == Some(tid_str.as_str()) {
                todo.completed = archived;
                todo.completed_at = if archived { Some(now) } else { None };
            }
        }
        if archived {
            self.evict_thread_markdown_state(thread_id);
            self.sync_tray_attention_badge();
            if self.active_thread == Some(thread_id) {
                self.active_thread = self
                    .threads
                    .iter()
                    .find(|t| t.id != thread_id && !t.archived && !t.is_trashed() && !t.is_assistant_bot)
                    .map(|t| t.id);
            }
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn toggle_star_turn(
        &mut self,
        thread_id: ThreadId,
        turn_id: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id)
            && let Some(tu) = t.turns.iter_mut().find(|tu| tu.id == turn_id)
        {
            tu.starred = !tu.starred;
            t.recompute_starred_count();
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    /// Mueve un chat existente dentro de un proyecto específico o fuera de proyectos
    /// (por ejemplo a `general_chat_dir()`), actualizando `working_dir`, estado de `long_run`
    /// y forzando compactación segura de sesión CLI para el nuevo directorio.
    pub(in crate::app) fn move_thread_to_dir(
        &mut self,
        thread_id: ThreadId,
        target_dir: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(pos) = self.threads.iter().position(|t| t.id == thread_id) else {
            return;
        };
        if self.threads[pos].working_dir == target_dir {
            return;
        }
        let old_dir = self.threads[pos].working_dir.clone();
        let tid_s = thread_id.to_string();
        let _ = orchestrator_runtime::long_run::move_run(&old_dir, &target_dir, &tid_s);

        self.threads[pos].working_dir = target_dir.clone();
        // Reset CLI session resume binding safely so the next turn carries context into the new cwd.
        self.threads[pos].cli_sessions = [None, None, None, None];
        self.threads[pos].compact_pending = !self.threads[pos].turns.is_empty();

        if !is_general_chat_dir(&target_dir) {
            self.ensure_project_open(&target_dir);
            self.reveal_project_in_sidebar(&target_dir);
        }
        if self.active_thread == Some(thread_id) {
            self.working_dir = target_dir;
            self.refresh_workspace_entries(cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Reordena un chat al soltarlo sobre otro chat (en Fijados, dentro de un proyecto,
    /// en Recientes o en Archivados), conservando o actualizando carpeta/fijado según la sección destino.
    pub(in crate::app) fn drop_thread_onto_thread(
        &mut self,
        dragged_id: ThreadId,
        target_id: ThreadId,
        target_section: usize,
        cx: &mut Context<Self>,
    ) {
        if dragged_id == target_id {
            return;
        }
        let Some(from_idx) = self.threads.iter().position(|t| t.id == dragged_id) else {
            return;
        };
        let Some(to_idx) = self.threads.iter().position(|t| t.id == target_id) else {
            return;
        };
        if self.threads[from_idx].is_assistant_bot
            || self.threads[to_idx].is_assistant_bot
            || self.threads[from_idx].is_trashed()
            || self.threads[to_idx].is_trashed()
        {
            return;
        }
        // Archivado solo reordena entre chats archivados (no archiva ni desarchiva por arrastre accidental).
        if target_section == 3 || self.threads[from_idx].archived || self.threads[to_idx].archived {
            if !(target_section == 3
                && self.threads[from_idx].archived
                && self.threads[to_idx].archived)
            {
                return;
            }
            if reorder_thread_in_vec(&mut self.threads, dragged_id, target_id) {
                self.save_workspace_snapshot();
                cx.notify();
            }
            return;
        }

        let mut changed = false;
        let target_dir = self.threads[to_idx].working_dir.clone();
        match target_section {
            // Fijados: fija el chat arrastrado y lo ubica en la posición destino sin cambiar su carpeta.
            0 => {
                if !self.threads[from_idx].pinned {
                    self.threads[from_idx].pinned = true;
                    changed = true;
                }
            }
            // Dentro de una carpeta de proyecto: desfija si venía de Fijados y lo mueve a la carpeta destino.
            1 => {
                if self.threads[from_idx].pinned {
                    self.threads[from_idx].pinned = false;
                    changed = true;
                }
                if self.threads[from_idx].working_dir != target_dir {
                    self.move_thread_to_dir(dragged_id, target_dir, cx);
                    changed = true;
                }
            }
            // Recientes: desfija si venía de Fijados; si venía de la carpeta expandida actual lo saca a chat general.
            2 => {
                if self.threads[from_idx].pinned {
                    self.threads[from_idx].pinned = false;
                    changed = true;
                }
                if self.is_project_folder_visible_expanded(&self.threads[from_idx].working_dir) {
                    let dir = self.space_chat_dir();
                    self.move_thread_to_dir(dragged_id, dir, cx);
                    changed = true;
                }
            }
            _ => {}
        }

        if reorder_thread_in_vec(&mut self.threads, dragged_id, target_id) {
            changed = true;
        }
        if changed {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    /// Mueve un chat a la papelera (recuperable durante 15 días antes de purgarse).
    pub(in crate::app) fn delete_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        self.trash_thread_without_snapshot(thread_id);
        self.sync_tray_attention_badge();
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(super) fn trash_thread_without_snapshot(&mut self, thread_id: ThreadId) {
        if self.renaming_thread.is_some_and(|(id, _)| id == thread_id) {
            self.renaming_thread = None;
        }
        if self.split_thread == Some(thread_id) {
            self.split_thread = None;
        }
        let Some(pos) = self.threads.iter().position(|t| t.id == thread_id) else {
            return;
        };
        if let Some(run_id) = self.threads[pos].active_run_id.take() {
            self.orchestrator.stop_agent(run_id);
            self.run_to_thread.remove(&run_id);
            self.last_event_at_by_run.remove(&run_id);
            self.turn_started_at.remove(&run_id);
            self.first_delta_at.remove(&run_id);
            self.last_tool_at.remove(&run_id);
            self.turn_model_ids.remove(&run_id);
            self.watchdog_killed_runs.remove(&run_id);
            self.pending_md_break.remove(&run_id);
            self.delegation_logged.remove(&run_id);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let wd = self.threads[pos].working_dir.clone();
        let _ = orchestrator_runtime::long_run::stop_run(&wd, &thread_id.to_string());
        self.threads[pos].mark_trashed(now);
        if self.active_thread == Some(thread_id) {
            self.active_thread = self
                .threads
                .iter()
                .find(|t| t.id != thread_id && !t.is_trashed() && !t.archived && !t.is_assistant_bot)
                .or_else(|| self.threads.iter().find(|t| t.id != thread_id && !t.is_trashed() && !t.archived))
                .map(|t| t.id);
        }
    }

    /// Recupera un chat desde la papelera.
    pub(in crate::app) fn restore_trashed_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        let mut restored_dir = None;
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.trashed_at = None;
            restored_dir = Some(t.working_dir.clone());
        }
        if let Some(dir) = restored_dir
            && !is_general_chat_dir(&dir)
            && usable_working_dir(&dir)
        {
            self.ensure_project_open(&dir);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Elimina definitivamente un chat (borrado permanente desde la papelera).
    pub(in crate::app) fn permanently_delete_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        self.dismissed_threads.insert(thread_id);
        if self.renaming_thread.is_some_and(|(id, _)| id == thread_id) {
            self.renaming_thread = None;
        }
        if self.split_thread == Some(thread_id) {
            self.split_thread = None;
        }
        let Some(pos) = self.threads.iter().position(|t| t.id == thread_id) else {
            return;
        };
        if let Some(run_id) = self.threads[pos].active_run_id {
            self.orchestrator.stop_agent(run_id);
            self.run_to_thread.remove(&run_id);
            self.last_event_at_by_run.remove(&run_id);
            self.turn_started_at.remove(&run_id);
            self.first_delta_at.remove(&run_id);
            self.last_tool_at.remove(&run_id);
            self.turn_model_ids.remove(&run_id);
            self.watchdog_killed_runs.remove(&run_id);
            self.pending_md_break.remove(&run_id);
            self.delegation_logged.remove(&run_id);
        }
        self.terminal_drafts.remove(&Some(thread_id));
        self.terminal_sessions.retain(|(owner, _, _), _| *owner != Some(thread_id));
        self.composers.quotes.forget(thread_id);
        self.composers.edits.forget(thread_id);
        self.schedule_draft_write(true, cx);
        let removed = self.threads.remove(pos);
        let _ = orchestrator_runtime::long_run::stop_run(&removed.working_dir, &thread_id.to_string());
        orchestrator_runtime::pinned_rules::remove_thread_rules(&thread_id.to_string());
        self.long_run_retry_counts.remove(&thread_id);
        self.pending_steer_attachments.remove(&thread_id);
        self.forget_turn_views(thread_id, &removed.turns.iter().map(|turn| turn.id).collect());
        let tid_str = thread_id.to_string();
        for todo in &mut self.todos {
            if todo.thread_id.as_deref() == Some(tid_str.as_str()) {
                todo.thread_id = None;
            }
        }
        if self.active_thread == Some(thread_id) {
            self.active_thread = self
                .threads
                .iter()
                .find(|t| !t.is_trashed() && !t.archived && !t.is_assistant_bot)
                .or_else(|| self.threads.iter().find(|t| !t.is_trashed() && !t.archived))
                .map(|t| t.id);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Recupera un proyecto (y sus chats en papelera) desde la papelera.
    pub(in crate::app) fn restore_trashed_project(&mut self, project_path: &str, cx: &mut Context<Self>) {
        let Some(pos) = self.trashed_projects.iter().position(|p| p.path == project_path) else {
            return;
        };
        let proj = self.trashed_projects.remove(pos);
        let dir = PathBuf::from(&proj.path);
        if usable_working_dir(&dir) {
            self.ensure_project_open(&dir);
            if let Some(sec_id) = proj.section_id
                && let Some(sec) = self.project_sections.iter_mut().find(|s| s.id == sec_id)
                && !sec.projects.iter().any(|p| p == &proj.path)
            {
                sec.projects.push(proj.path.clone());
            }
        }
        for t in &mut self.threads {
            if t.is_trashed() && t.working_dir == dir {
                t.trashed_at = None;
            }
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Elimina definitivamente un proyecto de la papelera (y sus chats en papelera).
    pub(in crate::app) fn permanently_delete_trashed_project(
        &mut self,
        project_path: &str,
        cx: &mut Context<Self>,
    ) {
        self.trashed_projects.retain(|p| p.path != project_path);
        let dir = PathBuf::from(project_path);
        let doomed: Vec<ThreadId> = self
            .threads
            .iter()
            .filter(|t| t.is_trashed() && t.working_dir == dir)
            .map(|t| t.id)
            .collect();
        for tid in doomed {
            self.permanently_delete_thread(tid, cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    /// Vacía completamente la papelera (elimina definitivamente chats y proyectos en papelera).
    pub(in crate::app) fn empty_trash(&mut self, cx: &mut Context<Self>) {
        let doomed: Vec<ThreadId> = self
            .threads
            .iter()
            .filter(|t| t.is_trashed())
            .map(|t| t.id)
            .collect();
        self.trashed_projects.clear();
        for tid in doomed {
            self.permanently_delete_thread(tid, cx);
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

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

    pub(in crate::app) fn stop_active_thread(&mut self, cx: &mut Context<Self>) {
        let Some(run_id) = self.active_thread_ref().and_then(|t| t.active_run_id) else {
            return;
        };
        self.orchestrator.stop_agent(run_id);
        self.run_to_thread.remove(&run_id);
        self.turn_model_ids.remove(&run_id);
        self.last_event_at_by_run.remove(&run_id);
        self.turn_started_at.remove(&run_id);
        self.first_delta_at.remove(&run_id);
        self.last_tool_at.remove(&run_id);
        self.watchdog_killed_runs.remove(&run_id);
        self.pending_md_break.remove(&run_id);
        self.delegation_logged.remove(&run_id);
        let mut stopped_tid: Option<(ThreadId, PathBuf)> = None;
        if let Some(t) = self.active_thread_mut() {
            stopped_tid = Some((t.id, t.working_dir.clone()));
            t.active_run_id = None;
            t.interrupting = false;
            if !t.queued_prompts.is_empty() {
                t.queue_paused = true;
            }
            if let Some(ix) = t.active_turn_ix.take()
                && let Some(turn) = t.turns.get_mut(ix)
            {
                turn.status = AgentStatus::Idle;
                turn.status_reason = Some("Detenido".into());
            }
        }
        if let Some((tid, dir)) = stopped_tid {
            self.long_run_retry_counts.remove(&tid);
            let _ = orchestrator_runtime::long_run::stop_run(&dir, &tid.to_string());
            let tid_str = tid.to_string();
            let run_id_str = run_id.to_string();
            let now = chrono::Utc::now().timestamp();
            for s in self
                .delegated
                .iter_mut()
                .chain(self.subagent_cache.values_mut())
            {
                let matches = s.parent_run.as_deref() == Some(run_id_str.as_str())
                    || (s.parent_run.is_some() && s.thread_id == tid_str);
                if matches && orchestrator_runtime::coordination::is_session_running(s) {
                    s.status = "Interrumpido".into();
                    s.heartbeat_at = now;
                }
            }
            std::thread::spawn(move || {
                let _ = orchestrator_runtime::coordination::cancel_delegated_sessions_for_thread(
                    Some(&tid_str),
                    Some(&run_id_str),
                    "Detenido al parar el agente principal",
                );
            });
        }
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn stop_subagent_session(&mut self, run_id: &str, cx: &mut Context<Self>) {
        let now = chrono::Utc::now().timestamp();
        for s in self
            .delegated
            .iter_mut()
            .chain(self.subagent_cache.values_mut())
        {
            if s.run_id == run_id && orchestrator_runtime::coordination::is_session_running(s) {
                s.status = "Interrumpido".into();
                s.heartbeat_at = now;
            }
        }
        let rid = run_id.to_string();
        std::thread::spawn(move || {
            let _ = orchestrator_runtime::coordination::cancel_session(
                &rid,
                "Detenido por el usuario",
            );
        });
        cx.notify();
    }

    pub(in crate::app) fn pick_working_dir(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Selecciona la carpeta del proyecto".into()),
        });
        cx.spawn(async move |weak_self, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(dir) = paths.into_iter().next()
            {
                let _ = weak_self.update(cx, |this, cx| {
                    this.ensure_project_open(&dir);
                    this.working_dir = dir.clone();
                    if let Some(t) = this.active_thread_mut() {
                        let old_dir = t.working_dir.clone();
                        let tid_s = t.id.to_string();
                        if old_dir != dir {
                            let _ = orchestrator_runtime::long_run::move_run(&old_dir, &dir, &tid_s);
                        }
                        t.working_dir = dir;
                    }
                    this.refresh_workspace_entries(cx);
                    this.save_workspace_snapshot();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(in crate::app) fn rebuild_workspace_entity_index(&mut self) {
        use orchestrator_runtime::predictive::{EntityKind, MentionEntity, WorkspaceEntityIndex};

        let mut raw: Vec<MentionEntity> = Vec::new();
        let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();

        // 1. Open projects
        for proj in &self.open_projects {
            if is_general_chat_dir(proj) {
                continue;
            }
            let path_s = proj.to_string_lossy().to_string();
            let folder = short_file_label(&path_s);
            if folder.is_empty() {
                continue;
            }
            let boost = if self.pinned_projects.contains(proj) { 48 } else { 36 };
            raw.push(MentionEntity {
                kind: EntityKind::Project,
                id: folder.clone(),
                label: folder,
                detail: compact_display_dir(&path_s),
                path_or_ref: path_s,
                aliases: Vec::new(),
                boost,
            });
        }

        // 2. Nested repos
        for repo in &self.nested_repos {
            let full_s = repo.to_string_lossy().to_string();
            let folder = short_file_label(&full_s);
            if folder.is_empty() {
                continue;
            }
            let rel_path = repo
                .strip_prefix(&self.working_dir)
                .ok()
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| folder.clone());
            let mut aliases = Vec::new();
            if !rel_path.eq_ignore_ascii_case(&folder) {
                aliases.push(rel_path.clone());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Repo,
                id: folder,
                label: rel_path,
                detail: "repo".to_string(),
                path_or_ref: full_s,
                aliases,
                boost: 42,
            });
        }

        // 3. Workspace crates / packages
        raw.extend(self.workspace_crates.iter().cloned());

        // 4. Skills
        for s in &self.skills {
            if s.name.trim().is_empty() {
                continue;
            }
            let slash_bonus = self.autocomplete_usage.slash_bonus(&s.name, now_secs).clamp(0, 30);
            raw.push(MentionEntity {
                kind: EntityKind::Skill,
                id: s.name.clone(),
                label: s.name.clone(),
                detail: s.description.clone(),
                path_or_ref: s.path.to_string_lossy().to_string(),
                aliases: s.triggers.clone(),
                boost: 28 + slash_bonus,
            });
        }

        // 5. Git branches
        for b in &self.git_publish_branches {
            let trimmed = b.trim();
            if trimmed.is_empty() {
                continue;
            }
            raw.push(MentionEntity {
                kind: EntityKind::Branch,
                id: trimmed.to_string(),
                label: trimmed.to_string(),
                detail: "git branch".to_string(),
                path_or_ref: trimmed.to_string(),
                aliases: Vec::new(),
                boost: 24,
            });
        }
        let cur_branch = self.git_publish_branch.trim();
        if !cur_branch.is_empty()
            && !self
                .git_publish_branches
                .iter()
                .any(|b| b.trim().eq_ignore_ascii_case(cur_branch))
        {
            raw.push(MentionEntity {
                kind: EntityKind::Branch,
                id: cur_branch.to_string(),
                label: cur_branch.to_string(),
                detail: "git branch".to_string(),
                path_or_ref: cur_branch.to_string(),
                aliases: Vec::new(),
                boost: 26,
            });
        }

        // 6. MCP Bridges (catalog + custom)
        for b in bridges::CATALOG {
            let mut aliases = Vec::new();
            if !b.name.eq_ignore_ascii_case(b.id) {
                aliases.push(b.name.to_string());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Bridge,
                id: b.id.to_string(),
                label: b.name.to_string(),
                detail: format!("{} · {}", b.category, b.command),
                path_or_ref: b.id.to_string(),
                aliases,
                boost: 22,
            });
        }
        for cb in &self.custom_bridges {
            if cb.id.trim().is_empty() {
                continue;
            }
            let mut aliases = Vec::new();
            if !cb.name.is_empty() && !cb.name.eq_ignore_ascii_case(&cb.id) {
                aliases.push(cb.name.clone());
            }
            let detail = if !cb.description.trim().is_empty() {
                cb.description.clone()
            } else {
                cb.command_or_url.clone()
            };
            raw.push(MentionEntity {
                kind: EntityKind::Bridge,
                id: cb.id.clone(),
                label: if cb.name.is_empty() { cb.id.clone() } else { cb.name.clone() },
                detail,
                path_or_ref: cb.id.clone(),
                aliases,
                boost: 22,
            });
        }

        // 7. Models
        for m in self.available_models_cached().iter() {
            if m.id.trim().is_empty() {
                continue;
            }
            let mut aliases = Vec::new();
            if let Some((_, short_id)) = m.id.rsplit_once('/')
                && !short_id.is_empty()
                && !short_id.eq_ignore_ascii_case(&m.id)
            {
                aliases.push(short_id.to_string());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Model,
                id: m.id.clone(),
                label: m.label.clone(),
                detail: m.hint.clone(),
                path_or_ref: m.id.clone(),
                aliases,
                boost: 16,
            });
        }

        // 8. Presets
        for p in orchestrator_runtime::presets::list_presets(Some(&self.working_dir), None) {
            if p.id.trim().is_empty() {
                continue;
            }
            raw.push(MentionEntity {
                kind: EntityKind::Preset,
                id: p.id.clone(),
                label: p.name.clone(),
                detail: p.description.clone(),
                path_or_ref: p.id.clone(),
                aliases: Vec::new(),
                boost: 18,
            });
        }

        // 9. Recent threads (up to 20 non-archived, non-trashed)
        for th in self
            .threads
            .iter()
            .filter(|t| !t.archived && !t.is_trashed())
            .take(20)
        {
            let full_id = th.id.to_string();
            let short_id: String = full_id.chars().take(8).collect();
            let proj_folder = short_file_label(&th.working_dir.to_string_lossy());
            raw.push(MentionEntity {
                kind: EntityKind::Thread,
                id: short_id,
                label: th.title.clone(),
                detail: proj_folder,
                path_or_ref: full_id,
                aliases: Vec::new(),
                boost: 14,
            });
        }

        // 10. Configured remote peers
        for peer in &self.peers.peers {
            let peer_id = if !peer.label.trim().is_empty() {
                peer.label.trim().to_string()
            } else {
                peer.id.clone()
            };
            if peer_id.is_empty() {
                continue;
            }
            let mut aliases = Vec::new();
            if !peer.id.is_empty() && !peer.id.eq_ignore_ascii_case(&peer_id) {
                aliases.push(peer.id.clone());
            }
            raw.push(MentionEntity {
                kind: EntityKind::Peer,
                id: peer_id.clone(),
                label: if peer.label.is_empty() { peer_id } else { peer.label.clone() },
                detail: peer.origin.clone(),
                path_or_ref: peer.id.clone(),
                aliases,
                boost: 20,
            });
        }

        // 11. Recent symbols
        raw.extend(self.workspace_recent_symbols.iter().cloned());

        // 12. Top workspace directories (up to 40 depth <= 2 dirs)
        let mut dir_count = 0usize;
        for e in &self.workspace_entries {
            if !e.is_dir || e.rel_path == "./" {
                continue;
            }
            let norm = e.rel_path.replace('\\', "/").trim_end_matches('/').to_string();
            if norm.is_empty() || norm == "." || norm.matches('/').count() > 1 {
                continue;
            }
            raw.push(MentionEntity {
                kind: EntityKind::Directory,
                id: norm.clone(),
                label: norm.clone(),
                detail: "dir".to_string(),
                path_or_ref: norm,
                aliases: Vec::new(),
                boost: 12,
            });
            dir_count += 1;
            if dir_count >= 40 {
                break;
            }
        }

        // Deduplicate by (kind, lowercase id), retaining the highest boost.
        let mut dedup: Vec<MentionEntity> = Vec::with_capacity(raw.len());
        let mut idx_map: HashMap<(EntityKind, String), usize> = HashMap::new();
        for ent in raw {
            let key = (ent.kind, ent.id.to_ascii_lowercase());
            if let Some(&pos) = idx_map.get(&key) {
                if ent.boost > dedup[pos].boost {
                    dedup[pos] = ent;
                }
            } else {
                idx_map.insert(key, dedup.len());
                dedup.push(ent);
            }
        }

        self.workspace_entity_index = std::sync::Arc::new(WorkspaceEntityIndex {
            entities: dedup,
            repo_commands: self.workspace_repo_commands.clone(),
        });
    }

    pub(in crate::app) fn refresh_workspace_entries(&mut self, cx: &mut Context<Self>) {
        let dir = self.working_dir.clone();
        let mut recent_files_for_syms: Vec<String> = Vec::new();
        let mut seen_rf: HashSet<String> = HashSet::new();
        if let Some(th) = self.active_thread_ref() {
            for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(4) {
                for mf in &turn.modified_files {
                    let norm = mf.path.replace('\\', "/");
                    if !norm.is_empty() && seen_rf.insert(norm.to_ascii_lowercase()) {
                        recent_files_for_syms.push(norm);
                    }
                }
                for af in &turn.analyzed_files {
                    let norm = af.replace('\\', "/");
                    if !norm.is_empty() && seen_rf.insert(norm.to_ascii_lowercase()) {
                        recent_files_for_syms.push(norm);
                    }
                }
            }
        }
        for df in &self.diff_files {
            let norm = df.path.replace('\\', "/");
            if !norm.is_empty() && seen_rf.insert(norm.to_ascii_lowercase()) {
                recent_files_for_syms.push(norm);
            }
        }
        recent_files_for_syms.truncate(12);

        let target_dir = dir.clone();
        cx.spawn(async move |weak, cx| {
            let (entries, skills_list, nested_repos, workspace_crates, repo_commands, recent_syms) = cx
                .background_executor()
                .spawn(async move {
                    use orchestrator_runtime::predictive::WorkspaceEntityIndex;
                    let entries = scan_workspace_entries(&dir);
                    let skills_list = skills::discover_skills(&dir);
                    let nested_repos = detect_nested_repos(&dir);
                    let workspace_crates = WorkspaceEntityIndex::detect_workspace_crates(&dir);
                    let repo_commands = WorkspaceEntityIndex::detect_repo_commands(&dir);
                    let recent_syms =
                        WorkspaceEntityIndex::extract_recent_symbols(&dir, &recent_files_for_syms, 12);
                    (
                        entries,
                        skills_list,
                        nested_repos,
                        workspace_crates,
                        repo_commands,
                        recent_syms,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.working_dir != target_dir {
                    return;
                }
                this.workspace_entries = entries;
                this.skills = skills_list;
                this.nested_repos = nested_repos;
                this.workspace_crates = workspace_crates;
                this.workspace_repo_commands = repo_commands;
                this.workspace_recent_symbols = recent_syms;
                this.rebuild_workspace_entity_index();
                if this.autocomplete.is_some() {
                    this.refresh_autocomplete(cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn refresh_autocomplete(&mut self, cx: &mut Context<Self>) -> bool {
        let had_ac = self.autocomplete.is_some();
        let (text, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };

        if let Some((start, end, query)) = extract_trigger_at_cursor(&text, cursor, '@') {
            if self.workspace_entries.is_empty() {
                self.refresh_workspace_entries(cx);
            }
            if self.workspace_entity_index.entities.is_empty() {
                self.rebuild_workspace_entity_index();
            }
            let recent_files: HashSet<String> = self
                .active_thread_ref()
                .map(|th| {
                    th.turns
                        .iter()
                        .rev()
                        .take(8)
                        .flat_map(|tu| {
                            tu.modified_files
                                .iter()
                                .map(|m| m.path.replace('\\', "/").to_ascii_lowercase())
                                .chain(
                                    tu.analyzed_files
                                        .iter()
                                        .map(|p| p.replace('\\', "/").to_ascii_lowercase()),
                                )
                        })
                        .collect()
                })
                .unwrap_or_default();

            let lang = self.ui_language;
            let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
            let in_general = is_general_chat_dir(&self.working_dir);
            let mut scored: Vec<(i32, AtAutocompleteItem)> = Vec::new();
            let entity_to_at_item = |ent: orchestrator_runtime::predictive::MentionEntity| {
                let token = ent.kind.at_insert_token(&ent.id);
                let detail = if !ent.label.is_empty() && !ent.label.eq_ignore_ascii_case(&ent.id) {
                    if ent.detail.is_empty() {
                        ent.label.clone()
                    } else {
                        format!("{} · {}", ent.label, ent.detail)
                    }
                } else {
                    ent.detail.clone()
                };
                AtAutocompleteItem {
                    display: token.clone(),
                    insert_token: token,
                    detail,
                    badge: ent.kind.prefix_tag().to_string(),
                    kind: AtItemKind::Entity(ent.kind),
                }
            };

            // `@path/file.rs#symbol` precision symbol completion powered by `code_intel::symbol_ranges_for_file`.
            if let Some((file_part, sym_query)) = query.split_once('#')
                && !file_part.trim().is_empty()
                && !in_general
            {
                let rel_norm = file_part.trim().trim_start_matches(['/', '\\']);
                let full_path = self.working_dir.join(rel_norm);
                if full_path.is_file()
                    && orchestrator_runtime::code_intel::is_skeleton_supported(&full_path)
                    && let Ok(src) = std::fs::read_to_string(&full_path)
                {
                    let spans = orchestrator_runtime::code_intel::symbol_ranges_for_file(&full_path, &src);
                    let mut seen_syms = std::collections::HashSet::<String>::new();
                    for sp in spans {
                        // Extract primary identifier from signature (e.g. `pub fn foo(...)` -> `foo`).
                        let ident = sp
                            .signature
                            .split(['(', '<', '{', ':', '='])
                            .next()
                            .unwrap_or(&sp.signature)
                            .split_whitespace()
                            .last()
                            .unwrap_or("")
                            .trim();
                        if ident.len() < 2 || !seen_syms.insert(ident.to_string()) {
                            continue;
                        }
                        if let Some(sc) = fuzzy_match_score(sym_query, ident) {
                            let tok = format!("@{rel_norm}#{ident}");
                            scored.push((
                                sc + 120,
                                AtAutocompleteItem {
                                    display: tok.clone(),
                                    insert_token: tok,
                                    detail: rel_norm.to_string(),
                                    badge: "sym".to_string(),
                                    kind: AtItemKind::Entity(
                                        orchestrator_runtime::predictive::EntityKind::Symbol,
                                    ),
                                },
                            ));
                        }
                    }
                }
            }

            if scored.is_empty() && is_prefixed_at_entity_query(&query) {
                for (sc, ent) in self.workspace_entity_index.search_at_entities(&query, 12) {
                    scored.push((sc + 140, entity_to_at_item(ent)));
                }
            } else if scored.is_empty() && !query.contains('#') {
                let virtuals: &[(&str, AtItemKind, &str)] = if in_general {
                    &[
                        ("errors", AtItemKind::VirtualErrors, crate::i18n::tr(lang, "errors", "errores")),
                        ("last", AtItemKind::VirtualLast, crate::i18n::tr(lang, "last turn", "último turno")),
                    ]
                } else {
                    &[
                        ("diff", AtItemKind::VirtualDiff, "git diff"),
                        ("errors", AtItemKind::VirtualErrors, crate::i18n::tr(lang, "errors", "errores")),
                        ("last", AtItemKind::VirtualLast, crate::i18n::tr(lang, "last turn", "último turno")),
                    ]
                };
                for &(virt, kind, badge) in virtuals {
                    if let Some(sc) = fuzzy_match_score(&query, virt) {
                        let bonus = self.autocomplete_usage.file_bonus(virt, now_secs);
                        let tok = format!("@{virt}");
                        scored.push((
                            sc + bonus + if query.is_empty() { 45 } else { 55 },
                            AtAutocompleteItem {
                                display: tok.clone(),
                                insert_token: tok,
                                detail: String::new(),
                                badge: badge.to_string(),
                                kind,
                            },
                        ));
                    }
                }
                let ent_limit = if query.is_empty() { 5 } else { 12 };
                for (sc, ent) in self.workspace_entity_index.search_at_entities(&query, ent_limit) {
                    let adj = if query.is_empty() { sc.min(90) } else { sc };
                    scored.push((adj, entity_to_at_item(ent)));
                }
                if query.chars().count() >= 2 {
                    for (sc, ent) in self
                        .workspace_entity_index
                        .search_at_entities(&format!("#{query}"), 4)
                    {
                        scored.push((sc - 8, entity_to_at_item(ent)));
                    }
                }
                for e in &self.workspace_entries {
                    if let Some(mut sc) = fuzzy_match_score(&query, &e.rel_path) {
                        let norm = e.rel_path.replace('\\', "/").to_ascii_lowercase();
                        if recent_files.contains(&norm) {
                            sc += 65;
                        }
                        sc += self.autocomplete_usage.file_bonus(&norm, now_secs);
                        let tok = format!("@{}", e.rel_path);
                        let (kind, badge) = if e.is_dir {
                            (AtItemKind::Dir, crate::i18n::tr(lang, "folder", "carpeta"))
                        } else {
                            (AtItemKind::File, crate::i18n::tr(lang, "file", "archivo"))
                        };
                        scored.push((
                            sc,
                            AtAutocompleteItem {
                                display: tok.clone(),
                                insert_token: tok,
                                detail: String::new(),
                                badge: badge.to_string(),
                                kind,
                            },
                        ));
                    }
                }
            }
            scored.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| a.1.display.len().cmp(&b.1.display.len()))
                    .then_with(|| a.1.display.cmp(&b.1.display))
            });
            let mut seen_toks = HashSet::<String>::new();
            let items: Vec<AtAutocompleteItem> = scored
                .into_iter()
                .filter(|(_, item)| seen_toks.insert(item.insert_token.to_ascii_lowercase()))
                .take(12)
                .map(|(_, item)| item)
                .collect();
            if !in_general && items.iter().any(|e| e.kind == AtItemKind::VirtualDiff) {
                let dir = self.working_dir.clone();
                let stale = self
                    .cached_git_diff_stat
                    .get(&dir)
                    .is_none_or(|(ts, _)| ts.elapsed() >= std::time::Duration::from_secs(20));
                if stale {
                    cx.spawn(async move |weak, cx| {
                        let stat_out = cx
                            .background_executor()
                            .spawn(async move {
                                let mut cmd = std::process::Command::new("git");
                                cmd.args(["diff", "--stat"]).current_dir(&dir);
                                #[cfg(target_os = "windows")]
                                {
                                    use std::os::windows::process::CommandExt as _;
                                    cmd.creation_flags(0x0800_0000);
                                }
                                cmd.output()
                                    .ok()
                                    .filter(|o| o.status.success())
                                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                    .unwrap_or_default()
                            })
                            .await;
                        let _ = weak.update(cx, |this, _| {
                            let d = this.working_dir.clone();
                            if this.cached_git_diff_stat.len() >= 32
                                && !this.cached_git_diff_stat.contains_key(&d)
                                && let Some(oldest) = this
                                    .cached_git_diff_stat
                                    .iter()
                                    .min_by_key(|(_, (ts, _))| *ts)
                                    .map(|(k, _)| k.clone())
                            {
                                this.cached_git_diff_stat.remove(&oldest);
                            }
                            this.cached_git_diff_stat
                                .insert(d, (std::time::Instant::now(), stat_out));
                        });
                    })
                    .detach();
                }
            }
            self.autocomplete = Some(AutocompleteKind::AtFiles {
                start,
                end,
                selected_ix: 0,
                items,
            });
            self.inline_ghost_suggestion = None;
        } else if let Some((start, end, query)) = extract_trigger_at_cursor(&text, cursor, '/') {
            let now_secs = orchestrator_runtime::autocomplete_usage::now_unix_secs();
            let native_commands = orchestrator_runtime::slash::autocomplete();
            let mut seen_names = std::collections::HashSet::<String>::new();
            let mut scored: Vec<(i32, SkillInfo)> = native_commands
                .iter()
                .chain(self.skills.iter())
                .filter(|s| seen_names.insert(s.name.to_ascii_lowercase()))
                .filter_map(|s| {
                    let name_sc = fuzzy_match_score(&query, &s.name).map(|v| v + 40);
                    let desc_sc = fuzzy_match_score(&query, &s.description);
                    let cat_sc = fuzzy_match_score(&query, s.category).map(|v| v.saturating_sub(5));
                    let best = [name_sc, desc_sc, cat_sc].into_iter().flatten().max()?;
                    let freq_bonus = self.autocomplete_usage.slash_bonus(&s.name, now_secs);
                    Some((best + freq_bonus, s.clone()))
                })
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
            let items: Vec<SkillInfo> = scored.into_iter().take(12).map(|(_, s)| s).collect();
            if items.is_empty() && !query.is_empty() {
                self.autocomplete = None;
            } else {
                self.autocomplete = Some(AutocompleteKind::SlashSkills {
                    start,
                    end,
                    selected_ix: 0,
                    items,
                });
                self.inline_ghost_suggestion = None;
            }
        } else {
            self.autocomplete = None;
        }
        if had_ac || self.autocomplete.is_some() {
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(in crate::app) fn move_autocomplete_selection(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let Some(ac) = self.autocomplete.as_mut() else {
            return false;
        };
        let (sel, len) = match ac {
            AutocompleteKind::AtFiles { selected_ix, items, .. } => (selected_ix, items.len()),
            AutocompleteKind::SlashSkills { selected_ix, items, .. } => (selected_ix, items.len()),
        };
        if len == 0 {
            return false;
        }
        let next = (*sel as isize + delta).rem_euclid(len as isize) as usize;
        if *sel != next {
            *sel = next;
            cx.notify();
        }
        true
    }

    pub(in crate::app) fn accept_selected_autocomplete(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let token = match self.autocomplete.as_ref() {
            Some(AutocompleteKind::AtFiles { selected_ix, items, .. }) => items
                .get((*selected_ix).min(items.len().saturating_sub(1)))
                .map(|e| e.insert_token.clone()),
            Some(AutocompleteKind::SlashSkills { selected_ix, items, .. }) => items
                .get((*selected_ix).min(items.len().saturating_sub(1)))
                .map(|s| format!("/{}", s.name)),
            None => None,
        };
        if let Some(tok) = token {
            self.apply_autocomplete_token(tok, window, cx);
            true
        } else {
            false
        }
    }

    pub(in crate::app) fn clear_composer_ephemeral_overlays(&mut self) {
        self.autocomplete = None;
        self.inline_ghost_suggestion = None;
        self.inline_ghost_from_curated = false;
        self.dismissed_ghost_prefix = None;
        self.last_ghost_text.clear();
    }

    pub(in crate::app) fn dismiss_inline_ghost_suggestion(&mut self, cx: &mut Context<Self>) {
        let Some(dismissed) = self.inline_ghost_suggestion.take() else {
            return;
        };
        let draft = self.prompt_input.read(cx).value().to_string();
        let current_line = draft.rsplit('\n').next().unwrap_or(&draft);
        let trimmed_line = current_line.trim_start().to_string();
        let trimmed_draft = draft.trim_start().to_string();
        self.autocomplete_usage
            .record_dismiss(&trimmed_line, &dismissed);
        self.autocomplete_usage.save_async();
        self.inline_ghost_from_curated = false;
        self.dismissed_ghost_prefix = Some(trimmed_draft);
        cx.notify();
    }

    fn get_or_build_prediction_index(
        &self,
        key: PredictionIndexKey,
        last_ai_markdown: &str,
        active_th: Option<&ChatThread>,
        modified_files: &[String],
        analyzed_files: &[String],
        has_error_turn: bool,
        next_plan_step: Option<&str>,
    ) -> std::sync::Arc<orchestrator_runtime::predictive::TurnPredictionIndex> {
        if let Ok(guard) = self.prediction_index_cache.lock()
            && let Some((cached_key, cached_idx)) = guard.as_ref()
            && cached_key == &key
        {
            return cached_idx.clone();
        }
        let extra_ai_markdowns: Vec<String> = active_th
            .map(|th| {
                th.turns
                    .iter()
                    .rev()
                    .filter(|t| !t.is_user)
                    .skip(1)
                    .take(3)
                    .map(|t| {
                        t.frozen_markdown
                            .as_deref()
                            .unwrap_or(t.markdown_text.as_str())
                            .to_string()
                    })
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let terminal_tail = self
            .embedded_terminal
            .as_ref()
            .map(|t| t.filtered_tail_for_chat(30))
            .unwrap_or_default();
        let diff_files: Vec<String> = self
            .diff_files
            .iter()
            .take(16)
            .map(|d| d.path.clone())
            .collect();

        use orchestrator_runtime::predictive::EntityKind;
        let mut repo_names = Vec::new();
        let mut skill_names = Vec::new();
        let mut branch_names = Vec::new();
        let mut bridge_names = Vec::new();
        let mut model_names = Vec::new();
        for ent in &self.workspace_entity_index.entities {
            match ent.kind {
                EntityKind::Repo | EntityKind::Project => repo_names.push(ent.id.clone()),
                EntityKind::Skill => skill_names.push(ent.id.clone()),
                EntityKind::Branch => branch_names.push(ent.id.clone()),
                EntityKind::Bridge => bridge_names.push(ent.id.clone()),
                EntityKind::Model => model_names.push(ent.id.clone()),
                _ => {}
            }
        }
        let repo_commands = self.workspace_entity_index.repo_commands.clone();

        let input = orchestrator_runtime::predictive::TurnPredictionInput {
            last_ai_markdown: last_ai_markdown.to_string(),
            modified_files: modified_files.to_vec(),
            diff_files,
            analyzed_files: analyzed_files.to_vec(),
            terminal_tail,
            has_error_turn,
            prefer_spanish_ui: self.ui_language != crate::i18n::UiLanguage::En,
            next_plan_step: next_plan_step.map(str::to_string),
            extra_ai_markdowns,
            repo_names,
            skill_names,
            branch_names,
            bridge_names,
            model_names,
            repo_commands,
        };
        let built = std::sync::Arc::new(
            orchestrator_runtime::predictive::TurnPredictionIndex::build(&input),
        );
        if let Ok(mut guard) = self.prediction_index_cache.lock() {
            *guard = Some((key, built.clone()));
        }
        built
    }

    /// Calcula una sugerencia inline ultra-rápida (`<0.5ms`, `$0`) para completar con `Tab`
    /// devolviendo `(sufijo, vino_de_curado)` para evitar lock-in de Stage (f) sobre tiers superiores.
    #[cfg(test)]
    pub(in crate::app) fn compute_inline_ghost_suggestion(&self, text: &str, cursor: usize) -> Option<String> {
        self.compute_inline_ghost_suggestion_with_tier(text, cursor).0
    }

    pub(in crate::app) fn compute_inline_ghost_suggestion_with_tier(
        &self,
        text: &str,
        cursor: usize,
    ) -> (Option<String>, bool) {
        if self.autocomplete.is_some() {
            return (None, false);
        }
        let mut cursor_byte = cursor.min(text.len());
        while cursor_byte > 0 && !text.is_char_boundary(cursor_byte) {
            cursor_byte -= 1;
        }
        // Solo sugiere si el cursor está al final del texto o al final de la línea actual.
        let tail_after_cursor = &text[cursor_byte..];
        if !tail_after_cursor.is_empty() && !tail_after_cursor.starts_with('\n') {
            return (None, false);
        }
        let before_cursor = &text[..cursor_byte];
        let line_start = before_cursor.rfind('\n').map_or(0, |i| i + 1);
        let current_line = &before_cursor[line_start..];
        let trimmed = current_line.trim_start();
        let trimmed_chars = trimmed.chars().count();
        if trimmed_chars < 2 {
            return (None, false);
        }

        // 1. Argumentos frecuentes y dinámicos de comandos `/slash` (ES + EN, insensible a mayúsculas).
        if trimmed.starts_with('/') {
            let skill_names: Vec<&str> = self.skills.iter().map(|s| s.name.as_str()).collect();
            let presets_owned =
                orchestrator_runtime::presets::list_presets(Some(&self.working_dir), None);
            let preset_ids: Vec<&str> = presets_owned.iter().map(|p| p.id.as_str()).collect();
            let mut recent_for_citar: Vec<String> = Vec::new();
            if let Some(th) = self.active_thread_ref() {
                for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(3) {
                    for mf in &turn.modified_files {
                        let norm = mf.path.replace('\\', "/");
                        if !norm.is_empty() && !recent_for_citar.contains(&norm) {
                            recent_for_citar.push(norm);
                        }
                    }
                }
            }
            for df in &self.diff_files {
                let norm = df.path.replace('\\', "/");
                if !norm.is_empty() && !recent_for_citar.contains(&norm) {
                    recent_for_citar.push(norm);
                }
            }
            for e in self.workspace_entries.iter().filter(|e| !e.is_dir).take(64) {
                let norm = e.rel_path.replace('\\', "/");
                if !norm.is_empty() && !recent_for_citar.contains(&norm) {
                    recent_for_citar.push(norm);
                }
            }
            let recent_file_refs: Vec<&str> =
                recent_for_citar.iter().map(String::as_str).collect();
            let peer_names: Vec<&str> = self
                .peers
                .peers
                .iter()
                .map(|p| {
                    if !p.label.trim().is_empty() {
                        p.label.trim()
                    } else {
                        p.id.as_str()
                    }
                })
                .filter(|s| !s.is_empty())
                .collect();
            let models_rc = self.available_models_cached();
            let model_ids: Vec<&str> = models_rc.iter().map(|m| m.id.as_str()).collect();
            if let Some(suffix) = complete_slash_ghost_arg(
                trimmed,
                &skill_names,
                &preset_ids,
                &recent_file_refs,
                &peer_names,
                &model_ids,
            ) {
                return (Some(suffix), false);
            }
            return (None, false);
        }

        // Contexto vivo del hilo activo (última respuesta del asistente, archivos, errores, plan).
        let active_th = self.active_thread_ref();
        let last_ai = active_th.and_then(|th| th.turns.iter().rev().find(|t| !t.is_user));
        let last_ai_text: &str = last_ai
            .map(|t| t.frozen_markdown.as_deref().unwrap_or(t.markdown_text.as_str()))
            .unwrap_or("");
        let mut recent_mod_files: Vec<String> = Vec::new();
        let mut recent_analyzed_files: Vec<String> = Vec::new();
        if let Some(th) = active_th {
            for turn in th.turns.iter().rev().filter(|t| !t.is_user).take(3) {
                for mf in &turn.modified_files {
                    let norm = mf.path.replace('\\', "/");
                    if !norm.is_empty() && !recent_mod_files.contains(&norm) {
                        recent_mod_files.push(norm);
                    }
                }
                for af in &turn.analyzed_files {
                    let norm = af.replace('\\', "/");
                    if !norm.is_empty()
                        && !recent_mod_files.contains(&norm)
                        && !recent_analyzed_files.contains(&norm)
                    {
                        recent_analyzed_files.push(norm);
                    }
                }
            }
        }

        let mut thread_user_phrases: Vec<String> = Vec::new();
        let mut prior_user_folded: HashSet<String> = HashSet::new();
        if let Some(th) = active_th {
            for turn in th.turns.iter().rev().filter(|t| t.is_user).take(24) {
                if let Some(clean) =
                    orchestrator_runtime::autocomplete_usage::extract_clean_phrase(&turn.user_text)
                {
                    let folded =
                        orchestrator_runtime::autocomplete_usage::fold_spanish(clean.trim());
                    if prior_user_folded.insert(folded) {
                        thread_user_phrases.push(clean);
                    }
                }
            }
        }

        // Fix 2-char cue-word regression & `.take(64)` truncation bug:
        // Enable 2-char lookup right after file action cues ("edit ", "fix ", "revisa ", "edita ")
        // and prioritize exact basename/rel prefix matches before substring hits.
        let last_tok = current_line.rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");
        let last_tok_low = last_tok.trim_start_matches('@').to_ascii_lowercase();
        let prev_word_folded = if trimmed.len() > last_tok.len() {
            trimmed[..trimmed.len() - last_tok.len()]
                .split_whitespace()
                .last()
                .map(orchestrator_runtime::autocomplete_usage::fold_spanish)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let is_file_cue = !prev_word_folded.is_empty() && is_file_action_cue_word(&prev_word_folded);
        let looks_like_file_tok = last_tok_low.contains('/')
            || last_tok_low.contains('.')
            || last_tok_low.contains('_')
            || last_tok.starts_with('@');
        // Gate workspace scan strictly on real file cues or path-like tokens (matches
        // `predict_ghost_suggestion_with_tier` so normal prose words don't allocate ~2,400 Strings).
        let wants_ws_files = (is_file_cue && last_tok_low.len() >= 2) || looks_like_file_tok;
        let workspace_files: Vec<String> = if wants_ws_files {
            let mut prefix_hits: Vec<String> = Vec::new();
            let mut sub_hits: Vec<String> = Vec::new();
            for e in &self.workspace_entries {
                if e.is_dir {
                    continue;
                }
                let norm = e.rel_path.replace('\\', "/");
                let low = norm.to_ascii_lowercase();
                let base = low.rsplit('/').next().unwrap_or(&low);
                if base.starts_with(&last_tok_low) || low.starts_with(&last_tok_low) {
                    prefix_hits.push(norm);
                    if prefix_hits.len() >= 64 {
                        break;
                    }
                } else if sub_hits.len() < 32 && low.contains(&last_tok_low) {
                    sub_hits.push(norm);
                }
            }
            if prefix_hits.len() < 64 {
                prefix_hits.extend(sub_hits.into_iter().take(64 - prefix_hits.len()));
            }
            prefix_hits
        } else {
            Vec::new()
        };

        let has_error = last_ai.is_some_and(|t| {
            t.error_text.is_some() || t.status == AgentStatus::Error
        });
        let next_plan_step = last_ai
            .and_then(|t| t.task_plan.as_ref())
            .and_then(first_unfinished_plan_step);
        let term_rev = self
            .embedded_terminal
            .as_ref()
            .map_or(0, |t| t.revision());
        let pred_key = PredictionIndexKey {
            thread_id: active_th.map(|t| t.id),
            turn_count: active_th.map_or(0, |t| t.turns.len()),
            last_ai_status: last_ai.map(|t| match t.status {
                AgentStatus::Idle => 0,
                AgentStatus::Thinking => 1,
                AgentStatus::Waiting => 2,
                AgentStatus::Completed => 3,
                AgentStatus::Error => 4,
            }),
            last_ai_len: last_ai_text.len(),
            modified_files_len: recent_mod_files.len(),
            analyzed_files_len: recent_analyzed_files.len(),
            has_error,
            diff_seq: self.diff_seq,
            terminal_rev: term_rev,
            prefer_spanish_ui: self.ui_language != crate::i18n::UiLanguage::En,
            next_plan_step: next_plan_step.clone(),
            working_dir: self.working_dir.clone(),
            entity_count: self.workspace_entity_index.entities.len(),
        };
        let turn_index = self.get_or_build_prediction_index(
            pred_key,
            last_ai_text,
            active_th,
            &recent_mod_files,
            &recent_analyzed_files,
            has_error,
            next_plan_step.as_deref(),
        );
        let is_non_dev_chat = self.simple_mode
            || active_th.is_some_and(|t| t.is_assistant_bot)
            || is_general_chat_dir(&self.working_dir);
        let project_label = (!is_general_chat_dir(&self.working_dir))
            .then(|| short_file_label(&self.working_dir.to_string_lossy()));
        let active_project_dir = if is_general_chat_dir(&self.working_dir) {
            String::new()
        } else {
            self.working_dir.to_string_lossy().to_string()
        };
        let prefer_spanish = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
            trimmed,
            last_ai_text,
            self.ui_language != crate::i18n::UiLanguage::En,
        );

        let ctx = ContextualAutocompleteInput {
            trimmed,
            prefer_spanish,
            has_ai_turn: last_ai.is_some(),
            last_ai_markdown: last_ai_text,
            has_error: has_error || turn_index.has_error,
            next_plan_step: next_plan_step.as_deref(),
            modified_files: &recent_mod_files,
            analyzed_files: &recent_analyzed_files,
            project_label: project_label.as_deref(),
            prior_user_folded: &prior_user_folded,
        };
        let pipeline_input = GhostPredictionInput {
            current_line,
            trimmed,
            usage: &self.autocomplete_usage,
            active_project_dir: &active_project_dir,
            now_secs: orchestrator_runtime::autocomplete_usage::now_unix_secs(),
            thread_user_phrases: &thread_user_phrases,
            workspace_files: &workspace_files,
            contextual: &ctx,
            turn_index: Some(turn_index.as_ref()),
            entity_index: Some(self.workspace_entity_index.as_ref()),
        };
        predict_ghost_suggestion_with_tier(&pipeline_input, is_non_dev_chat)
    }

    fn set_composer_text_and_cursor(
        &mut self,
        next: String,
        cursor_byte: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut clamped = cursor_byte.min(next.len());
        while clamped > 0 && !next.is_char_boundary(clamped) {
            clamped -= 1;
        }
        self.draft_was_empty = next.trim().is_empty();
        self.prompt_input.update(cx, |input, cx| {
            input.replace_all(next, window, cx);
            input.set_selected_range(clamped..clamped, cx);
            input.focus(window, cx);
        });
    }

    pub(in crate::app) fn accept_inline_ghost_suggestion(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let (current, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };
        let cur_line = current
            .get(..clamp_char_boundary(&current, cursor))
            .unwrap_or(&current)
            .rsplit('\n')
            .next()
            .unwrap_or(&current)
            .trim_start();
        self.autocomplete_usage.record_accept(cur_line, &suffix, false);
        self.autocomplete_usage.save_async();
        let (next, next_cursor) = apply_inline_ghost_full(&current, cursor, &suffix);
        self.last_ghost_text = next.clone();
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        let (next_g, from_cur) = self.compute_inline_ghost_suggestion_with_tier(&next, next_cursor);
        self.inline_ghost_suggestion = next_g;
        self.inline_ghost_from_curated = from_cur;
        cx.notify();
        true
    }

    /// Acepta una sola palabra del ghost suggestion (`Ctrl+→` / `Option+→` macOS) para completar por partes.
    pub(in crate::app) fn accept_inline_ghost_word(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(suffix) = self.inline_ghost_suggestion.take() else {
            return false;
        };
        let (current, cursor) = {
            let input = self.prompt_input.read(cx);
            (input.value().to_string(), input.cursor())
        };
        let cur_line = current
            .get(..clamp_char_boundary(&current, cursor))
            .unwrap_or(&current)
            .rsplit('\n')
            .next()
            .unwrap_or(&current)
            .trim_start();
        let (next, next_cursor, rest) = apply_inline_ghost_word(&current, cursor, &suffix);
        let accepted_len = suffix.len().saturating_sub(rest.len());
        let accepted_chunk = &suffix[..accepted_len];
        self.autocomplete_usage
            .record_accept(cur_line, accepted_chunk, true);
        self.autocomplete_usage.save_async();
        self.last_ghost_text = next.clone();
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        if rest.is_empty() {
            let (next_g, from_cur) =
                self.compute_inline_ghost_suggestion_with_tier(&next, next_cursor);
            self.inline_ghost_suggestion = next_g;
            self.inline_ghost_from_curated = from_cur;
        } else {
            self.inline_ghost_suggestion = Some(rest);
        }
        cx.notify();
        true
    }

    pub(in crate::app) fn trigger_mention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.prompt_input.read(cx);
        let (text, caret) = mention_at_cursor(input.value().to_string(), input.cursor());
        self.set_composer_text_and_cursor(text, caret, window, cx);
        self.refresh_autocomplete(cx);
    }

    pub(in crate::app) fn apply_autocomplete_token(
        &mut self,
        replacement: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project_hub_dir.is_some() {
            let current = self.project_hub_prompt_input.read(cx).value().to_string();
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let next = format!("{current}{sep}{replacement} ");
            if let Some(cmd) = replacement.strip_prefix('/') {
                self.autocomplete_usage.record_slash(cmd);
                self.autocomplete_usage.save_async();
            }
            self.project_hub_prompt_input.update(cx, |i, cx| {
                i.set_value(next, window, cx);
                i.focus(window, cx);
            });
            cx.notify();
            return;
        }
        let current = self.prompt_input.read(cx).value().to_string();
        let bounds = match &self.autocomplete {
            Some(AutocompleteKind::AtFiles { start, end, .. })
            | Some(AutocompleteKind::SlashSkills { start, end, .. }) => Some((*start, *end)),
            None => None,
        };
        let (next, next_cursor) = if let Some((start, end)) = bounds
            && start <= end
            && end <= current.len()
            && current.is_char_boundary(start)
            && current.is_char_boundary(end)
        {
            let head = &current[..start];
            let tail = current[end..].trim_start();
            let inserted_end = start + replacement.len() + 1;
            if tail.is_empty() {
                (format!("{head}{replacement} "), inserted_end)
            } else {
                (format!("{head}{replacement} {tail}"), inserted_end)
            }
        } else {
            let sep = if current.is_empty() || current.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let out = format!("{current}{sep}{replacement} ");
            let pos = out.len();
            (out, pos)
        };
        if let Some(cmd) = replacement.strip_prefix('/') {
            self.autocomplete_usage.record_slash(cmd);
            self.autocomplete_usage.save_async();
        } else if let Some(file) = replacement.strip_prefix('@') {
            self.autocomplete_usage.record_file(file);
            self.autocomplete_usage.save_async();
            // Proactively warm PASTE skeleton cache while the user finishes composing their prompt.
            if !matches!(file, "diff" | "errors" | "last") {
                let candidate = self.working_dir.join(file);
                if candidate.is_file() {
                    orchestrator_runtime::speculative_cache::prefetch_skeletons(vec![candidate]);
                }
            }
        }
        self.autocomplete = None;
        self.dismissed_ghost_prefix = None;
        self.set_composer_text_and_cursor(next.clone(), next_cursor, window, cx);
        let (next_g, from_cur) = self.compute_inline_ghost_suggestion_with_tier(&next, next_cursor);
        self.inline_ghost_suggestion = next_g;
        self.inline_ghost_from_curated = from_cur;
        cx.notify();
    }

    // --- History import ---
    pub(in crate::app) fn open_import_history(&mut self, cx: &mut Context<Self>) {
        self.active_modal = Some(ActiveModal::ImportHistory);
        self.history_loading = true;
        cx.notify();
        let task = cx.background_spawn(async move { history::list_recent_conversations(12) });
        cx.spawn(async move |weak_self, cx| {
            let items = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.history_items = items;
                this.history_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn import_conversation(&mut self, item: ImportedConversation, cx: &mut Context<Self>) {
        let thread_id = ThreadId::new();
        let cwd = item
            .working_dir
            .clone()
            .filter(|p| p.exists())
            .unwrap_or_else(|| self.working_dir.clone());
        let mut turns = Vec::with_capacity(item.turns.len());
        let model_label = self
            .available_models()
            .into_iter()
            .find(|model| model.kind == item.kind && !model.id.is_empty())
            .map(|m| m.label)
            .unwrap_or_else(|| item.kind.display_name().to_string());

        for t in item.turns {
            let tid = self.alloc_turn_id();
            let (user_text, markdown_text) = if t.is_user {
                (t.text, String::new())
            } else {
                (String::new(), t.text)
            };
            turns.push(ChatTurn {
                id: tid,
                is_user: t.is_user,
                user_text,
                attachments: Vec::new(),
                kind: item.kind,
                model_label: model_label.clone(),
                working_dir: cwd.clone(),
                status: AgentStatus::Completed,
                status_reason: None,
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: Vec::new(),
                show_analyzed: false,
                modified_files: Vec::new(),
                show_diffs: false,
                frozen_markdown: (!markdown_text.is_empty()).then(|| gpui::SharedString::from(markdown_text.clone())),
                markdown_text,
                markdown_state: None,
                ansi_parser: None,
                ansi_lines: Vec::new(),
                show_raw: false,
                tools: Vec::new(),
                process_logs: Vec::new(),
                show_tools: false,
                usage: UsageTotals::default(),
                error_text: None,
                cached_image_paths: Vec::new(),
                task_plan: None,
                show_tasks: true,
                compacted_note: None,
                starred: false,
            });
        }
        if turns.is_empty() {
            let tid = self.alloc_turn_id();
            let note = format!(
                "*Conversación de Antigravity lista para continuar (`{}`). Escribe abajo tu siguiente mensaje.*",
                &item.session_id.chars().take(8).collect::<String>()
            );
            turns.push(ChatTurn {
                id: tid,
                is_user: false,
                user_text: String::new(),
                attachments: Vec::new(),
                kind: item.kind,
                model_label: model_label.clone(),
                working_dir: cwd.clone(),
                status: AgentStatus::Completed,
                status_reason: None,
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: Vec::new(),
                show_analyzed: false,
                modified_files: Vec::new(),
                show_diffs: false,
                frozen_markdown: Some(gpui::SharedString::from(note.clone())),
                markdown_text: note,
                markdown_state: None,
                ansi_parser: None,
                ansi_lines: Vec::new(),
                show_raw: false,
                tools: Vec::new(),
                process_logs: Vec::new(),
                show_tools: false,
                usage: UsageTotals::default(),
                error_text: None,
                cached_image_paths: Vec::new(),
                task_plan: None,
                show_tasks: true,
                compacted_note: None,
                starred: false,
            });
        }

        let mut cli_sessions = [None, None, None, None];
        let mut cli_synced_turns = [0, 0, 0, 0];
        let slot = kind_slot(item.kind);
        cli_sessions[slot] = Some(item.session_id);
        cli_synced_turns[slot] = turns.len();

        self.ensure_project_open(&cwd);
        self.threads.insert(
            0,
            ChatThread {
                id: thread_id,
                title: item.title,
                working_dir: cwd.clone(),
                turns,
                active_run_id: None,
                active_turn_ix: None,
                interrupting: false,
                last_kind: item.kind,
                last_model_label: model_label,
                model_selection: None,
                permission_profile: self.access,
                cli_sessions,
                cli_synced_turns,
                cli_epoch_start: [0, 0, 0, 0],
                cli_epoch_lean: [false; 4],
                cli_epoch_bridges: Default::default(),
                cli_epoch_effort: [None; 4],
                compact_pending: false,
                draft_text: String::new(),
                draft_attachments: Vec::new(),
                cached_images: Vec::new(),
                queue_paused: false,
                queued_prompts: Vec::new(),
                auto_resume_at: None,
                auto_resume_prompt: None,
                usage: UsageTotals::default(),
                quota: None,
                pinned: false,
                archived: false,
                archived_at: None,
                trashed_at: None,
                is_assistant_bot: false,
                assistant_context: None,
                pinned_rules: Vec::new(),
                pinned_skills: Vec::new(),
                muted_skills: Vec::new(),
                last_active_skills: Vec::new(),
                worktree: None,
                needs_attention: None,
                attention_dismissed_turns: None,
                action_plan: None,
                action_plan_collapsed: false,
            persistent_mode: None,
                marathon: None,
                compaction_anchor: None,
                epoch_base_sha: None,
                anchor_refresh_in_flight: false,
                starred_count: 0,
            },
        );
        self.working_dir = cwd;
        self.active_thread = Some(thread_id);
        self.active_modal = None;
        self.refresh_workspace_entries(cx);
        self.save_workspace_snapshot();
        self.scroll_chat_to_bottom();
        cx.notify();
    }
}

/// Strips `prefix` from `text` using Unicode case-insensitive matching, always slicing on
/// verified UTF-8 character boundaries of `text` (never panics on uppercase/Unicode length changes).
pub(in crate::app) fn strip_prefix_case_insensitive<'a>(
    text: &'a str,
    prefix: &str,
) -> Option<&'a str> {
    let p_folded: Vec<char> = prefix.chars().flat_map(char::to_lowercase).collect();
    if p_folded.is_empty() {
        return Some(text);
    }
    let mut matched = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            if matched >= p_folded.len() || p_folded[matched] != lc {
                return None;
            }
            matched += 1;
        }
        if matched == p_folded.len() {
            return text.get(byte_idx + ch.len_utf8()..);
        }
    }
    None
}

/// Returns the non-empty suffix of `candidate` after stripping `prefix` case-insensitively.
pub(in crate::app) fn strip_prefix_case_insensitive_suffix(
    candidate: &str,
    prefix: &str,
) -> Option<String> {
    strip_prefix_case_insensitive(candidate, prefix)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Puntuación fuzzy en Rust puro (`<0.2ms` sobre 1200 archivos): prefijo exacto > nombre base >
/// iniciales de segmento (`dh` -> `delegate_handler.rs`) > subcadena > subsecuencia ordenada.
pub(in crate::app) fn fuzzy_match_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(10);
    }
    let cand = candidate.to_lowercase();
    if cand == q {
        return Some(240);
    }
    if cand.starts_with(&q) {
        return Some(190 - (cand.chars().count().min(60) as i32) / 4);
    }
    let basename = cand.rsplit(['/', '\\']).next().unwrap_or(&cand);
    if basename.starts_with(&q) {
        return Some(170 - (basename.chars().count().min(50) as i32) / 4);
    }
    if let Some(pos) = basename.find(&q) {
        return Some(135 - pos.min(40) as i32);
    }
    if let Some(pos) = cand.find(&q) {
        return Some(105 - (pos.min(60) as i32) / 2);
    }

    let q_chars: Vec<char> = q.chars().collect();
    let c_chars: Vec<char> = cand.chars().collect();
    let mut qi = 0usize;
    let mut score: i32 = 40;
    let mut prev_match: Option<usize> = None;
    for (ci, &cc) in c_chars.iter().enumerate() {
        if qi < q_chars.len() && cc == q_chars[qi] {
            let is_boundary = ci == 0
                || matches!(c_chars[ci - 1], '/' | '\\' | '_' | '-' | '.' | ' ');
            if is_boundary {
                score += 18;
            }
            if prev_match == Some(ci.saturating_sub(1)) {
                score += 10;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }
    (qi == q_chars.len()).then_some(score - (c_chars.len().min(80) as i32) / 5)
}

struct ContextualAutocompleteInput<'a> {
    trimmed: &'a str,
    prefer_spanish: bool,
    has_ai_turn: bool,
    last_ai_markdown: &'a str,
    has_error: bool,
    next_plan_step: Option<&'a str>,
    modified_files: &'a [String],
    analyzed_files: &'a [String],
    project_label: Option<&'a str>,
    prior_user_folded: &'a HashSet<String>,
}

fn first_unfinished_plan_step(plan: &orchestrator_core::TaskPlan) -> Option<String> {
    fn walk(nodes: &[orchestrator_core::TaskNode]) -> Option<String> {
        for node in nodes {
            if !node.children.is_empty()
                && let Some(child) = walk(&node.children)
            {
                return Some(child);
            }
            if node.status != orchestrator_core::TaskStatus::Completed {
                let title = node.title.trim();
                if !title.is_empty() {
                    return Some(title.chars().take(64).collect());
                }
            }
        }
        None
    }
    walk(&plan.tasks)
}

fn extract_backtick_tokens(markdown: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut parts = line.split('`');
        let _ = parts.next();
        while let Some(code) = parts.next() {
            let tok = code.trim();
            let char_len = tok.chars().count();
            if (4..=48).contains(&char_len)
                && !tok.chars().any(char::is_whitespace)
                && tok.chars().all(|c| {
                    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '#')
                })
            {
                let low = tok.to_ascii_lowercase();
                if !matches!(
                    low.as_str(),
                    "true" | "false" | "none" | "null" | "some" | "self" | "this" | "todo"
                ) && seen.insert(low)
                {
                    out.push(tok.to_string());
                    if out.len() >= 32 {
                        return out;
                    }
                }
            }
            let _ = parts.next();
        }
    }
    out
}

fn clean_md_inline(raw: &str) -> String {
    let mut s = raw
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string();
    // Strip markdown links [label](url) -> label
    while let Some(open) = s.find('[') {
        let Some(mid) = s[open..].find("](").map(|i| open + i) else {
            break;
        };
        let Some(close) = s[mid + 2..].find(')').map(|i| mid + 2 + i) else {
            break;
        };
        let label = s[open + 1..mid].to_string();
        s.replace_range(open..=close, &label);
    }
    s.trim_matches(|c: char| matches!(c, '?' | '¿' | '.' | ':' | ' ' | '\t' | '-' | '•' | '*'))
        .trim()
        .to_string()
}

fn truncate_clause(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    if let Some(sp) = prefix.rfind(' ')
        && sp >= max_chars / 2
    {
        return prefix[..sp].trim_end().to_string();
    }
    prefix.trim_end().to_string()
}

fn extract_reply_questions_and_options(markdown: &str, es_bonus: i32, en_bonus: i32) -> Vec<(i32, String)> {
    let mut out: Vec<(i32, String)> = Vec::new();
    let tail_lines: Vec<&str> = markdown
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .rev()
        .take(14)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if tail_lines.is_empty() {
        return out;
    }

    let mut has_question = false;
    let mut numbered_opts: Vec<String> = Vec::new();
    for line in &tail_lines {
        if line.contains('?') {
            has_question = true;
            let low = orchestrator_runtime::autocomplete_usage::fold_spanish(line);
            // Direct Spanish action offers: "¿Quieres que <X>?" -> "sí, quiero que <X>"
            for (needle, reply_prefix) in [
                ("¿quieres que ", "sí, quiero que "),
                ("quieres que ", "sí, quiero que "),
                ("¿te gustaria que ", "sí, me gustaría que "),
                ("te gustaria que ", "sí, me gustaría que "),
                ("¿aplicamos ", "sí, aplica "),
                ("aplicamos ", "sí, aplica "),
                ("¿hacemos ", "sí, haz "),
                ("¿lo subo ", "sí, súbelo "),
                ("¿lo aplico ", "sí, aplícalo "),
            ] {
                if let Some(pos) = low.find(needle) {
                    let start_chars = low[..pos].chars().count() + needle.chars().count();
                    let rest: String = line.chars().skip(start_chars).collect();
                    let before_q = rest.split('?').next().unwrap_or(&rest);
                    let cleaned = truncate_clause(&clean_md_inline(before_q), 62);
                    if cleaned.chars().count() >= 4 {
                        // If the question contains an " o " choice, suggest each choice too!
                        if let Some((a, b)) = cleaned.split_once(" o ") {
                            let ca = truncate_clause(a, 44);
                            let cb = truncate_clause(b, 44);
                            if ca.chars().count() >= 3 && cb.chars().count() >= 3 {
                                out.push((270 + es_bonus, format!("prefiero {ca}")));
                                out.push((268 + es_bonus, format!("prefiero {cb}")));
                                out.push((266 + es_bonus, format!("sí, {cb}")));
                                out.push((264 + es_bonus, format!("sí, {ca}")));
                            }
                        }
                        out.push((272 + es_bonus, format!("{reply_prefix}{cleaned}")));
                    }
                }
            }
            // Direct English action offers: "Would you like me to <X>?" -> "yes, please <X>"
            for needle in [
                "would you like me to ",
                "do you want me to ",
                "should i ",
                "want me to ",
            ] {
                if let Some(pos) = low.find(needle) {
                    let start_chars = low[..pos].chars().count() + needle.chars().count();
                    let rest: String = line.chars().skip(start_chars).collect();
                    let before_q = rest.split('?').next().unwrap_or(&rest);
                    let cleaned = truncate_clause(&clean_md_inline(before_q), 62);
                    if cleaned.chars().count() >= 4 {
                        if let Some((a, b)) = cleaned.split_once(" or ") {
                            let ca = truncate_clause(a, 44);
                            let cb = truncate_clause(b, 44);
                            if ca.chars().count() >= 3 && cb.chars().count() >= 3 {
                                out.push((270 + en_bonus, format!("i prefer {ca}")));
                                out.push((268 + en_bonus, format!("i prefer {cb}")));
                            }
                        }
                        out.push((272 + en_bonus, format!("yes, please {cleaned}")));
                    }
                }
            }
        }
        // Extract numbered options (e.g. "1. ..." / "2. ...") near the end of the reply.
        let stripped = line.trim_start_matches(|c: char| c.is_ascii_digit());
        if stripped.len() < line.len()
            && (stripped.starts_with(". ") || stripped.starts_with(") "))
        {
            let opt = truncate_clause(&clean_md_inline(&stripped[2..]), 48);
            if opt.chars().count() >= 4 {
                numbered_opts.push(opt);
            }
        }
    }

    if numbered_opts.len() >= 2 && has_question {
        let o1 = &numbered_opts[0];
        let o2 = &numbered_opts[1];
        out.push((262 + es_bonus, format!("opción 1: {o1}")));
        out.push((260 + es_bonus, format!("opción 2: {o2}")));
        out.push((258 + es_bonus, "vamos con la opción 1".into()));
        out.push((256 + es_bonus, "vamos con la opción 2".into()));
        out.push((255 + es_bonus, "aplica ambas opciones".into()));
        out.push((262 + en_bonus, format!("option 1: {o1}")));
        out.push((260 + en_bonus, format!("option 2: {o2}")));
        out.push((258 + en_bonus, "go with option 1".into()));
        out.push((256 + en_bonus, "go with option 2".into()));
        out.push((255 + en_bonus, "apply both options".into()));
    }

    if has_question {
        out.push((252 + es_bonus, "sí, hazlo por favor".into()));
        out.push((250 + es_bonus, "sí, adelante y verifica".into()));
        out.push((248 + es_bonus, "no, mejor ".into()));
        out.push((252 + en_bonus, "yes, go ahead".into()));
        out.push((250 + en_bonus, "yes, apply it and verify".into()));
        out.push((248 + en_bonus, "no, instead ".into()));
    }

    out
}

fn is_prefixed_at_entity_query(query: &str) -> bool {
    let q = query.trim();
    if q.starts_with('#') {
        return true;
    }
    let Some((prefix, _)) = q.split_once(':') else {
        return false;
    };
    let folded = orchestrator_runtime::autocomplete_usage::fold_spanish(prefix);
    matches!(
        folded.as_str(),
        "repo"
            | "proj"
            | "proyecto"
            | "skill"
            | "branch"
            | "rama"
            | "mcp"
            | "bridge"
            | "chat"
            | "hilo"
            | "model"
            | "modelo"
            | "preset"
            | "peer"
            | "equipo"
            | "dir"
            | "cmd"
            | "sym"
    )
}

fn complete_slash_ghost_arg(
    trimmed: &str,
    skill_names: &[&str],
    preset_ids: &[&str],
    recent_files: &[&str],
    peer_names: &[&str],
    model_ids: &[&str],
) -> Option<String> {
    // 1. Dynamic subcommand completions (checked before static table so `/skill pin ` wins over `/skill `).
    for prefix in [
        "/skill pin ",
        "/skill unpin ",
        "/skill mute ",
        "/skill unmute ",
    ] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &name in skill_names {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(name, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/preset ") {
        for &pid in preset_ids {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(pid, rest) {
                return Some(suffix);
            }
        }
        for &opt in &["list", "clear"] {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                return Some(suffix);
            }
        }
        return None;
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/citar ") {
        for &rel in recent_files {
            let base = rel.rsplit('/').next().unwrap_or(rel);
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, rest) {
                return Some(suffix);
            }
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(rel, rest) {
                return Some(suffix);
            }
        }
        return None;
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/offload ") {
        for &peer in peer_names {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(peer, rest) {
                return Some(suffix);
            }
        }
        for &opt in &["cargo test", "cargo build --release", "status"] {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                return Some(suffix);
            }
        }
        return None;
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/model ")
        .or_else(|| strip_prefix_case_insensitive(trimmed, "/modelo "))
    {
        if !rest.is_empty() {
            for &cand in model_ids {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(cand, rest) {
                    return Some(suffix);
                }
                if let Some((_, short)) = cand.rsplit_once('/')
                    && let Some(suffix) = strip_prefix_case_insensitive_suffix(short, rest)
                {
                    return Some(suffix);
                }
            }
        }
        return None;
    }

    // 2. Static table of frequent `/slash` arguments (ES + EN).
    const SLASH_ARGS: &[(&str, &[&str])] = &[
        ("/effort ", &["low", "medium", "high", "xhigh", "max", "auto"]),
        ("/goal ", &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"]),
        ("/compact ", &["nuevo", "new", "ia", "ai"]),
        ("/juego ", &["on", "off"]),
        ("/game ", &["on", "off"]),
        ("/memoria ", &["guardar ", "buscar ", "listar", "borrar "]),
        ("/memory ", &["save ", "search ", "list", "delete "]),
        ("/nota ", &["listar", "leer ", "titulo :: "]),
        ("/note ", &["list", "read ", "title :: "]),
        ("/recordar ", &["15 ", "30 ", "60 ", "listar", "hecho "]),
        ("/remind ", &["15 ", "30 ", "60 ", "list", "done "]),
        ("/agenda ", &["7", "agregar ", "hoy", "add ", "today"]),
        ("/undo ", &["confirmar", "confirm", "editar", "edit"]),
        ("/sync-skills ", &["push", "pull", "status"]),
        ("/recover ", &["24", "72", "168"]),
        ("/verify-play ", &["UI y consola sin errores", "UI and console zero errors", "perf y memoria"]),
        ("/plan ", &["arquitectura y pasos", "step-by-step architecture"]),
        ("/skill ", &["pin ", "unpin ", "mute ", "unmute ", "list", "crear ", "create "]),
        ("/pin ", &["regla: ", "siempre ", "nunca ", "rule: ", "always ", "never "]),
        ("/unpin ", &["all", "todo"]),
        ("/learn ", &["siempre ", "nunca ", "usa ", "always ", "never ", "use "]),
        ("/fork ", &["2", "3", "en paralelo"]),
        ("/sound ", &["on", "off", "pack ", "volume ", "test"]),
        ("/trust ", &["on", "off", "status"]),
        ("/colab ", &["status", "connect", "gpu", "run ", "disconnect"]),
        ("/canva ", &["presets", "scaffold ", "audit", "resize ", "rebrand ", "sales-kit"]),
        ("/whatsapp ", &["status", "send ", "connect", "qr"]),
        ("/spec ", &["arquitectura y criterios de aceptación", "architecture and acceptance criteria"]),
        ("/research ", &["profundo sobre ", "deep dive into ", "comparativa de "]),
        ("/cli ", &["list", "run ", "install "]),
        ("/preview ", &["open", "refresh", "close", "cdp"]),
        ("/publish ", &["draft", "pr", "push", "status"]),
        ("/diff ", &["review", "split", "all", "staged"]),
        ("/radar ", &["diff", "risk", "all"]),
        ("/compare ", &["blind ", "models ", "A vs B"]),
    ];
    for &(prefix, options) in SLASH_ARGS {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &opt in options {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }
    None
}

struct GhostPredictionInput<'a> {
    current_line: &'a str,
    trimmed: &'a str,
    usage: &'a orchestrator_runtime::autocomplete_usage::AutocompleteUsage,
    active_project_dir: &'a str,
    now_secs: u64,
    thread_user_phrases: &'a [String],
    workspace_files: &'a [String],
    contextual: &'a ContextualAutocompleteInput<'a>,
    turn_index: Option<&'a orchestrator_runtime::predictive::TurnPredictionIndex>,
    entity_index: Option<&'a orchestrator_runtime::predictive::WorkspaceEntityIndex>,
}

fn is_file_action_cue_word(folded_word: &str) -> bool {
    matches!(
        folded_word,
        "revisa"
            | "edita"
            | "abre"
            | "modifica"
            | "mira"
            | "checa"
            | "actualiza"
            | "corrige"
            | "arregla"
            | "archivo"
            | "fichero"
            | "check"
            | "edit"
            | "open"
            | "fix"
            | "update"
            | "review"
            | "file"
    )
}

/// Pipeline predictivo de ghost-text (`<1ms`, `$0`) en orden estricto de prioridad:
/// a) Prefijo exacto/sin tildes desde `AutocompleteUsage` + historial del hilo actual
/// b) Completado de palabra parcial + archivos del workspace/turno (incl. cue words `"revisa "`/`"edita "`/`"en "` + >=2 chars)
/// c) Continuación por similitud / ancla de últimas 2–3 palabras (frases recordadas + turnos del hilo)
/// d) Predictor Markov personal (trigramas -> bigramas `predict_next_phrase`)
/// e) Siguiente acción contextual derivada de la última respuesta del asistente
#[cfg(test)]
fn predict_ghost_suggestion_pipeline(input: &GhostPredictionInput<'_>) -> Option<String> {
    predict_ghost_suggestion_with_tier(input, false).0
}

/// Sugiere el archivo recién modificado/diff/analizado al terminar en una preposición/verbo de archivo
/// seguido de espacio (ej. `"arregla el bug en "` -> `"ota.rs"`).
fn suggest_trailing_context_file(input: &GhostPredictionInput<'_>) -> Option<String> {
    if !input.current_line.ends_with(char::is_whitespace) || input.trimmed.starts_with('/') {
        return None;
    }
    let last_word = input.trimmed.split_whitespace().last()?;
    let folded_last = orchestrator_runtime::autocomplete_usage::fold_spanish(last_word);
    let is_file_prep = is_file_action_cue_word(&folded_last)
        || matches!(folded_last.as_str(), "en" | "in" | "de" | "del" | "of" | "for" | "on" | "into");
    if !is_file_prep {
        return None;
    }
    let draft_low = input.trimmed.to_ascii_lowercase();
    let first_file = input
        .contextual
        .modified_files
        .iter()
        .chain(
            input
                .turn_index
                .into_iter()
                .flat_map(|t| t.recent_files.iter()),
        )
        .chain(input.contextual.analyzed_files.iter())
        .find_map(|path| {
            let fname = path.rsplit('/').next().unwrap_or(path);
            if fname.len() >= 3 && !draft_low.contains(&fname.to_ascii_lowercase()) {
                Some(fname)
            } else {
                None
            }
        })?;
    // Only inject after generic prepositions ("en", "in", "de", "of", "for", "on", "into") when the draft
    // mentions an edit/review/bug/code intent so normal prose isn't hijacked by filenames.
    let generic_prep = matches!(
        folded_last.as_str(),
        "en" | "in" | "de" | "del" | "of" | "for" | "on" | "into"
    );
    if generic_prep {
        let draft_folded = orchestrator_runtime::autocomplete_usage::fold_spanish(input.trimmed);
        let has_code_intent = [
            "bug", "error", "fallo", "cambio", "diff", "codigo", "code", "archivo", "file",
            "revis", "arregl", "corrig", "edit", "fix", "test", "prueba", "mejor", "optimiz",
            "refactor", "func", "modulo", "module", "problema", "issue",
        ]
        .iter()
        .any(|kw| draft_folded.contains(kw));
        if !has_code_intent {
            return None;
        }
    }
    Some(first_file.to_string())
}

fn predict_ghost_suggestion_with_tier(
    input: &GhostPredictionInput<'_>,
    is_non_dev_chat: bool,
) -> (Option<String>, bool) {
    let trimmed = input.trimmed;
    let trimmed_chars = trimmed.chars().count();
    if trimmed_chars < 2 {
        return (None, false);
    }
    let is_slash = trimmed.starts_with('/');
    let has_space = trimmed.chars().any(char::is_whitespace);
    let ends_with_space = input.current_line.ends_with(char::is_whitespace);
    let last_word = input
        .current_line
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or("");
    let last_word_chars = last_word.chars().count();

    // Unified scored candidate pool: `(score, suffix, from_curated)`.
    // Allows suppressed #1 candidates to fall back cleanly to the next-best candidate.
    let mut candidates: Vec<(i32, String, bool)> = Vec::new();

    // (1) Prefijo exacto/sin tildes desde hábitos repetidos (`count >= 2`) + historial del hilo actual.
    if !is_slash && trimmed_chars >= 3 {
        let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(trimmed);
        if let Some((raw_sc, suffix)) = input.usage.best_phrase_match_min_count(
            &folded_query,
            trimmed_chars,
            input.active_project_dir,
            input.now_secs,
            2,
        ) {
            candidates.push((520 + raw_sc.clamp(0, 180), suffix, false));
        }
        for (ix, phrase) in input.thread_user_phrases.iter().enumerate() {
            let p_chars = phrase.chars().count();
            if p_chars <= trimmed_chars + 2 {
                continue;
            }
            let folded_p = orchestrator_runtime::autocomplete_usage::fold_spanish(phrase);
            if !folded_p.starts_with(&folded_query) {
                continue;
            }
            let suffix: String = phrase.chars().skip(trimmed_chars).collect();
            if !suffix.is_empty() {
                let score = 560 - (ix as i32 * 8).min(80);
                candidates.push((score, suffix, false));
            }
        }
        // (1b) Plantillas con slots (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`, `{REPO}`, `{SKILL}`, ...)
        if let Some(tidx) = input.turn_index
            && let Some((raw_sc, suffix)) = orchestrator_runtime::predictive::match_template_for_draft(
                &input.usage.templates,
                trimmed,
                tidx,
                input.active_project_dir,
                input.now_secs,
            )
        {
            candidates.push((500 + raw_sc.clamp(0, 180), suffix, false));
        }
    }

    // (2) Entity-aware inline completion (repos, projects, skills, branches, bridges, models, presets,
    //     threads, peers, symbols, dirs).
    if !is_slash
        && let Some(eidx) = input.entity_index
        && let Some((raw_sc, suffix)) =
            eidx.suggest_inline_entity(input.current_line, trimmed, last_word, ends_with_space)
    {
        let mapped = if raw_sc >= 265 {
            465 + (raw_sc - 260).clamp(0, 140)
        } else {
            375 + (raw_sc - 220).clamp(0, 110)
        };
        candidates.push((mapped, suffix, false));
    }

    // (3a) Inyección contextual de archivo modificado/diff/analizado tras preposición + espacio.
    if !is_slash
        && !is_non_dev_chat
        && let Some(file_sfx) = suggest_trailing_context_file(input)
    {
        candidates.push((460, file_sfx, false));
    }

    // (3b) Completado de palabra parcial + archivos contextuales del turno / diff / backticks / workspace.
    if !last_word.is_empty() && !last_word.starts_with('/') && !last_word.starts_with('@') {
        let has_prev_words = trimmed.len() > last_word.len();
        let prev_word_folded = if has_prev_words {
            trimmed[..trimmed.len() - last_word.len()]
                .split_whitespace()
                .last()
                .map(orchestrator_runtime::autocomplete_usage::fold_spanish)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let is_file_cue = !prev_word_folded.is_empty() && is_file_action_cue_word(&prev_word_folded);
        let looks_like_file_token = last_word.contains('_')
            || last_word.contains('.')
            || last_word.contains('/')
            || last_word.contains('-');
        let min_tok_chars = if is_file_cue { 2 } else { 3 };

        if last_word_chars >= min_tok_chars {
            let mut tok_cands: Vec<(i32, String)> = Vec::new();
            if has_prev_words || looks_like_file_token {
                let mut push_file_list = |base_bonus: i32, list: &[String]| {
                    for rel in list {
                        let base = rel.rsplit('/').next().unwrap_or(rel);
                        if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, last_word) {
                            let score = base_bonus - (base.len().min(60) as i32);
                            tok_cands.push((score, suffix));
                        } else if let Some(suffix) =
                            strip_prefix_case_insensitive_suffix(rel, last_word)
                        {
                            let score = (base_bonus - 20) - (rel.len().min(100) as i32);
                            tok_cands.push((score, suffix));
                        }
                    }
                };
                push_file_list(300, input.contextual.modified_files);
                if let Some(tidx) = input.turn_index {
                    push_file_list(280, &tidx.recent_files);
                }
                push_file_list(260, input.contextual.analyzed_files);

                if last_word_chars >= 3 {
                    let syms_cow: std::borrow::Cow<'_, [String]> =
                        if let Some(tidx) = input.turn_index {
                            std::borrow::Cow::Borrowed(&tidx.backtick_symbols)
                        } else if !input.contextual.last_ai_markdown.is_empty() {
                            std::borrow::Cow::Owned(extract_backtick_tokens(
                                input.contextual.last_ai_markdown,
                            ))
                        } else {
                            std::borrow::Cow::Borrowed(&[])
                        };
                    for sym in syms_cow.iter() {
                        if let Some(suffix) = strip_prefix_case_insensitive_suffix(sym, last_word) {
                            let score = 270 - (sym.len().min(60) as i32);
                            tok_cands.push((score, suffix));
                        }
                    }
                }
            }

            if (is_file_cue || looks_like_file_token) && !input.workspace_files.is_empty() {
                for rel in input.workspace_files {
                    let freq = input.usage.file_bonus(rel, input.now_secs).min(80);
                    let base = rel.rsplit('/').next().unwrap_or(rel);
                    if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, last_word) {
                        let score = 210 + freq - (base.len().min(80) as i32);
                        tok_cands.push((score, suffix));
                    } else if let Some(suffix) =
                        strip_prefix_case_insensitive_suffix(rel, last_word)
                    {
                        let score = 190 + freq - (rel.len().min(120) as i32);
                        tok_cands.push((score, suffix));
                    }
                }
            }

            tok_cands.sort_by(|a, b| b.0.cmp(&a.0));
            for (raw_sc, suffix) in tok_cands.into_iter().take(4) {
                candidates.push((320 + raw_sc.clamp(0, 220), suffix, false));
            }
        }
    }

    // (4) Respuesta contextual directa al turno vivo del asistente (preguntas, errores, archivos tocados, plan).
    let short_live_cue = trimmed.split_whitespace().count() <= 2
        && input.turn_index.is_some_and(|t| t.has_error || !t.reply_questions.is_empty())
        && trimmed
            .split_whitespace()
            .next()
            .is_some_and(|w| {
                let clean = w.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'));
                matches!(
                    orchestrator_runtime::autocomplete_usage::fold_spanish(clean).as_str(),
                    "si" | "no" | "hazlo" | "aplica" | "arregla" | "corrige" | "fix" | "yes"
                        | "apply" | "run"
                )
            });
    if input.contextual.has_ai_turn {
        // Bono moderado (+220): supera hábitos viejos/de otros proyectos y curado,
        // sin aplastar hábitos exactos recientes del mismo proyecto (520..700) ni plantillas.
        let live_bonus = if short_live_cue { 220 } else { 0 };
        for (raw_sc, suffix) in build_contextual_ghost_candidates(input.contextual, input.turn_index)
            .into_iter()
            .take(4)
        {
            candidates.push((180 + live_bonus + raw_sc, suffix, false));
        }
    }

    // Detectar idioma del borrador actual para no mezclar ES/EN cuando el usuario escribe en otro idioma que la UI.
    let draft_prefer_es = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
        trimmed,
        "",
        input.contextual.prefer_spanish,
    );

    let wrong_lang_prose = |s: &str| {
        if draft_prefer_es {
            orchestrator_runtime::autocomplete_usage::is_likely_english_prose(s)
        } else {
            orchestrator_runtime::autocomplete_usage::is_likely_spanish_prose(s)
        }
    };

    // (5) Continuación por similitud / ancla (hábitos repetidos `count >= 2` o mismo proyecto <24h).
    if !is_slash && (trimmed_chars >= 3 || (has_space && last_word_chars >= 2)) {
        if let Some((raw_sc, suffix)) = input.usage.suggest_similar_phrase(
            trimmed,
            input.active_project_dir,
            input.now_secs,
        ) && !wrong_lang_prose(&suffix)
        {
            candidates.push((300 + raw_sc.clamp(0, 110), suffix, false));
        }
        if !input.thread_user_phrases.is_empty() {
            let thread_scored: Vec<(String, i32)> = input
                .thread_user_phrases
                .iter()
                .enumerate()
                .map(|(ix, p)| (p.clone(), 110 - (ix as i32 * 6)))
                .collect();
            if let Some((raw_sc, suffix)) =
                orchestrator_runtime::autocomplete_usage::suggest_similar_in_phrases(
                    trimmed,
                    &thread_scored,
                )
                && !wrong_lang_prose(&suffix)
            {
                candidates.push((300 + raw_sc.clamp(0, 110), suffix, false));
            }
        }
    }

    // (6) Predictor Markov personal verificado (trigramas -> bigramas `count >= 2`, consciente del proyecto).
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some(markov) = input.usage.predict_next_phrase_in_project(
            trimmed,
            input.active_project_dir,
            input.now_secs,
        )
        && !markov.trim().is_empty()
        && !wrong_lang_prose(&markov)
    {
        candidates.push((310, markov, false));
    }

    // (6b) Inflexión verbal activa ES/EN (`está corr` -> `iendo`, `is run` -> `ning`, `ha rot` -> `o`).
    if !is_slash && !ends_with_space && last_word_chars >= 2 {
        let prefix_before_last = input
            .current_line
            .get(..input.current_line.len().saturating_sub(last_word.len()))
            .unwrap_or("");
        let mut prev_iter = prefix_before_last.split_whitespace().rev();
        if let Some(prev1) = prev_iter.next() {
            let prev2 = prev_iter.next();
            if let Some(inflected_sfx) =
                orchestrator_runtime::predictive::inflect_partial_verb(
                    prev2,
                    prev1,
                    last_word,
                    draft_prefer_es,
                )
            {
                candidates.push((295, inflected_sfx, false));
            }
        }
    }

    // (7) Predictor bilingüe (ES + EN) de cláusulas y colocaciones a mitad o inicio de oración.
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some(mid_clause) =
            orchestrator_runtime::autocomplete_usage::suggest_bilingual_continuation(
                input.current_line,
                input.contextual.last_ai_markdown,
                input.contextual.prefer_spanish,
                is_non_dev_chat,
            )
    {
        candidates.push((280, mid_clause, false));
    }

    // (8) Completado de palabra contextual (TurnPredictionIndex zero-scan con filtro gramatical -> fallback markdown + vocab ES/EN).
    if !is_slash && !ends_with_space && last_word_chars >= 3 {
        if let Some(tidx) = input.turn_index {
            let folded_last = orchestrator_runtime::autocomplete_usage::fold_spanish(last_word);
            let prefix_before_last = input
                .current_line
                .get(..input.current_line.len().saturating_sub(last_word.len()))
                .unwrap_or("");
            let mut prev_iter = prefix_before_last.split_whitespace().rev();
            let prev1 = prev_iter.next();
            let prev2 = prev_iter.next();
            if let Some(word_sfx) =
                tidx.complete_domain_word_contextual(prev2, prev1, &folded_last, last_word_chars)
            {
                let full_candidate = format!("{last_word}{word_sfx}");
                let wrong_lang_word = if draft_prefer_es {
                    orchestrator_runtime::autocomplete_usage::is_likely_english_only_word(
                        &full_candidate,
                    )
                } else {
                    orchestrator_runtime::autocomplete_usage::is_likely_spanish_only_word(
                        &full_candidate,
                    )
                };
                if !wrong_lang_word {
                    candidates.push((265, word_sfx, false));
                }
            }
        }
        if let Some(word_sfx) =
            orchestrator_runtime::autocomplete_usage::complete_word_in_context(
                input.current_line,
                if input.turn_index.is_some() {
                    ""
                } else {
                    input.contextual.last_ai_markdown
                },
                input.contextual.prefer_spanish,
                is_non_dev_chat,
            )
        {
            candidates.push((255, word_sfx, false));
        }
    }

    // (8b) N-gramas base embebidos ES/EN (cold-start natural desde el día 1, no bloqueado por `suppress_canned_mid_sentence`).
    // Las continuaciones multi-palabra (frase por delante) superan ligeramente al completado de 1 sola palabra (265).
    if !is_slash
        && (ends_with_space || last_word_chars >= 2)
        && let Some(base_pred) = orchestrator_runtime::predictive::predict_base_ngram(
            input.current_line,
            draft_prefer_es,
        )
    {
        let base_score = if base_pred.contains(' ') { 270 } else { 240 };
        candidates.push((base_score, base_pred, false));
    }

    // (9) Contexto de chat nuevo (sin turno IA previo) + frase reciente `count == 1`.
    if !input.contextual.has_ai_turn {
        for (raw_sc, suffix) in build_contextual_ghost_candidates(input.contextual, input.turn_index)
            .into_iter()
            .take(3)
        {
            candidates.push((60 + raw_sc, suffix, false));
        }
    }
    if !is_slash && trimmed_chars >= 3 {
        let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(trimmed);
        if let Some((raw_sc, suffix)) = input.usage.best_phrase_match_min_count(
            &folded_query,
            trimmed_chars,
            input.active_project_dir,
            input.now_secs,
            1,
        ) {
            candidates.push((220 + raw_sc.clamp(0, 60), suffix, false));
        }
    }

    // (10) Diccionario curado compacto ES/EN (cold start).
    // Silence > generic slop: once the user has rich personal history (>= 12 phrases), suppress
    // mid-sentence cold-start curated guesses unless the user is at the start of a prompt.
    let suppress_canned_mid_sentence =
        has_space && input.usage.phrases.len() >= 12 && !input.contextual.has_error;
    if !is_slash && !suppress_canned_mid_sentence && (ends_with_space || last_word_chars >= 2) {
        let curated = if is_non_dev_chat {
            orchestrator_runtime::autocomplete_usage::curated_general_fallback_suggestion(
                trimmed,
                input.contextual.prefer_spanish,
            )
        } else {
            orchestrator_runtime::autocomplete_usage::curated_fallback_suggestion(
                trimmed,
                input.contextual.prefer_spanish,
            )
        };
        if let Some(sfx) = curated {
            candidates.push((150, sfx, true));
        }
    }

    // Rank descending by score, preferring non-curated on ties, and skip suppressed candidates
    // so a dismissed #1 cleanly yields to the next-best candidate.
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
    for (_, raw_suffix, from_curated) in candidates {
        let suffix = if !is_slash
            && !trimmed.starts_with('@')
            && raw_suffix.chars().count()
                > orchestrator_runtime::predictive::MAX_GHOST_CLAUSE_CHARS
        {
            orchestrator_runtime::predictive::truncate_ghost_to_clause(
                &raw_suffix,
                orchestrator_runtime::predictive::MAX_GHOST_CLAUSE_CHARS,
            )
        } else {
            raw_suffix
        };
        if !suffix.is_empty() && !input.usage.is_suggestion_suppressed(trimmed, &suffix) {
            return (Some(suffix), from_curated);
        }
    }

    (None, false)
}

fn clamp_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn is_horizontal_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn chars_match_ghost_prefix(typed: char, ghost: char) -> bool {
    if typed == ghost || typed.to_lowercase().eq(ghost.to_lowercase()) {
        return true;
    }
    let ft = orchestrator_runtime::autocomplete_usage::fold_spanish(&typed.to_string());
    let fg = orchestrator_runtime::autocomplete_usage::fold_spanish(&ghost.to_string());
    ft == fg
}

/// Flicker-free prefix trimming on typing: if `new_text` extends `prev_text` at the cursor
/// (end of line or end of text) and the newly typed suffix matches the start of `current_ghost`
/// (exact, case-insensitive, or accent-folded char match), returns the remaining trimmed suffix.
/// Returns `Some("")` if the user typed the entire ghost suggestion (caller should recompute).
pub(in crate::app) fn advance_inline_ghost_on_typing(
    prev_text: &str,
    new_text: &str,
    cursor: usize,
    current_ghost: &str,
) -> Option<String> {
    if current_ghost.is_empty() || new_text.len() <= prev_text.len() {
        return None;
    }
    let cursor_byte = clamp_char_boundary(new_text, cursor);
    let tail_after_cursor = &new_text[cursor_byte..];
    if !tail_after_cursor.is_empty() && !tail_after_cursor.starts_with('\n') {
        return None;
    }
    let prev_before = prev_text.strip_suffix(tail_after_cursor)?;
    let new_before = &new_text[..cursor_byte];
    let typed = new_before.strip_prefix(prev_before)?;
    if typed.is_empty() || typed.contains('\n') {
        return None;
    }
    if let Some(rest) = current_ghost.strip_prefix(typed) {
        return Some(rest.to_string());
    }
    let mut g_chars = current_ghost.char_indices();
    for tc in typed.chars() {
        let (_, gc) = g_chars.next()?;
        if !chars_match_ghost_prefix(tc, gc) {
            return None;
        }
    }
    let next_byte = g_chars.next().map_or(current_ghost.len(), |(idx, _)| idx);
    Some(current_ghost[next_byte..].to_string())
}

fn sanitize_ghost_chunk<'a>(before: &str, chunk: &'a str, after: &str) -> &'a str {
    let mut out = chunk;
    if before.chars().last().is_some_and(is_horizontal_space) {
        out = out.trim_start_matches(is_horizontal_space);
    }
    if after.chars().next().is_some_and(is_horizontal_space) {
        out = out.trim_end_matches(is_horizontal_space);
    }
    out
}

/// Inserts the full ghost suggestion at `cursor`, avoiding double spaces and invalid UTF-8 cuts.
fn apply_inline_ghost_full(current: &str, cursor: usize, suffix: &str) -> (String, usize) {
    let insert_at = clamp_char_boundary(current, cursor);
    let before = &current[..insert_at];
    let after = &current[insert_at..];
    let clean = sanitize_ghost_chunk(before, suffix, after);
    let next = format!("{before}{clean}{after}");
    let next_cursor = insert_at + clean.len();
    (next, next_cursor)
}

/// Inserts one word from `suffix` at `cursor` (`Ctrl+Right`), preventing double spaces and
/// UTF-8 / Spanish accent mid-word cuts. Returns `(next_text, next_cursor, remaining_ghost)`.
fn apply_inline_ghost_word(current: &str, cursor: usize, suffix: &str) -> (String, usize, String) {
    let insert_at = clamp_char_boundary(current, cursor);
    let before = &current[..insert_at];
    let after = &current[insert_at..];

    let effective = if before.chars().last().is_some_and(is_horizontal_space) {
        suffix.trim_start_matches(is_horizontal_space)
    } else {
        suffix
    };

    // Consume optional leading spaces, then one full Unicode word (preserving accents/combining marks),
    // then the immediately following horizontal whitespace run so `rest` starts cleanly on the next word.
    let mut split_at = effective.len();
    let mut saw_non_ws = false;
    let mut in_trailing_ws = false;
    for (idx, ch) in effective.char_indices() {
        if is_horizontal_space(ch) {
            if saw_non_ws {
                in_trailing_ws = true;
                split_at = idx + ch.len_utf8();
            }
        } else if ch.is_whitespace() {
            if saw_non_ws {
                split_at = idx;
                break;
            }
        } else {
            if in_trailing_ws {
                split_at = idx;
                break;
            }
            saw_non_ws = true;
        }
    }

    let raw_chunk = &effective[..split_at];
    let rest = effective[split_at..].trim_start_matches(is_horizontal_space);
    let clean_chunk = sanitize_ghost_chunk(before, raw_chunk, after);
    let next = format!("{before}{clean_chunk}{after}");
    let next_cursor = insert_at + clean_chunk.len();
    (next, next_cursor, rest.to_string())
}

#[cfg(test)]
fn build_contextual_ghost_suggestion(ctx: &ContextualAutocompleteInput<'_>) -> Option<String> {
    build_contextual_ghost_candidates(ctx, None)
        .into_iter()
        .next()
        .map(|(_, suffix)| suffix)
}

fn strip_short_lead_in(trimmed: &str) -> Option<&str> {
    const LEAD_INS: &[&str] = &[
        "por favor, ",
        "por favor ",
        "please, ",
        "please ",
        "ahora, ",
        "ahora ",
        "oye, ",
        "oye ",
        "hey, ",
        "hey ",
        "now, ",
        "now ",
        "y ",
    ];
    for &prefix in LEAD_INS {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            let rest = rest.trim_start();
            if rest.chars().count() >= 2 {
                return Some(rest);
            }
        }
    }
    None
}

fn match_contextual_phrase_suffix(
    phrase: &str,
    folded_query: &str,
    query_chars: usize,
    prior_user_folded: &HashSet<String>,
) -> Option<String> {
    let folded_phrase = orchestrator_runtime::autocomplete_usage::fold_spanish(phrase);
    if prior_user_folded.contains(&folded_phrase) {
        return None;
    }
    if folded_phrase.starts_with(folded_query) && phrase.chars().count() > query_chars + 1 {
        let sfx: String = phrase.chars().skip(query_chars).collect();
        if !sfx.is_empty() {
            return Some(sfx);
        }
    } else if let Some(comma_idx) = phrase.find(", ")
        && comma_idx <= 6
    {
        let mut comma_less = String::with_capacity(phrase.len() - 1);
        comma_less.push_str(&phrase[..comma_idx]);
        comma_less.push_str(&phrase[comma_idx + 1..]);
        let folded_less = orchestrator_runtime::autocomplete_usage::fold_spanish(&comma_less);
        if !prior_user_folded.contains(&folded_less)
            && folded_less.starts_with(folded_query)
            && comma_less.chars().count() > query_chars + 1
        {
            let sfx: String = comma_less.chars().skip(query_chars).collect();
            if !sfx.is_empty() {
                return Some(sfx);
            }
        }
    }
    None
}

fn build_contextual_ghost_candidates(
    ctx: &ContextualAutocompleteInput<'_>,
    turn_index: Option<&orchestrator_runtime::predictive::TurnPredictionIndex>,
) -> Vec<(i32, String)> {
    let trimmed_chars = ctx.trimmed.chars().count();
    if trimmed_chars < 2 {
        return Vec::new();
    }
    let folded_query = orchestrator_runtime::autocomplete_usage::fold_spanish(ctx.trimmed);
    let lead_in_query: Option<(String, usize)> = strip_short_lead_in(ctx.trimmed).map(|rest| {
        (
            orchestrator_runtime::autocomplete_usage::fold_spanish(rest),
            rest.chars().count(),
        )
    });

    // Language bias: prioritize the user's current draft language (EN vs ES), then last reply, then UI language.
    // Sample a bounded window of `last_ai_markdown` (head 2KB + tail 4KB) to avoid cloning 100KB replies per keystroke.
    let ai_sample: std::borrow::Cow<'_, str> = if ctx.last_ai_markdown.len() <= 6_144 {
        std::borrow::Cow::Borrowed(ctx.last_ai_markdown)
    } else {
        let head_end = clamp_char_boundary(ctx.last_ai_markdown, 2_048);
        let tail_start = clamp_char_boundary(ctx.last_ai_markdown, ctx.last_ai_markdown.len() - 4_096);
        let mut s = String::with_capacity(6_160);
        s.push_str(&ctx.last_ai_markdown[..head_end]);
        s.push('\n');
        s.push_str(&ctx.last_ai_markdown[tail_start..]);
        std::borrow::Cow::Owned(s)
    };
    let ai_low = ai_sample.to_lowercase();
    let effective_es = orchestrator_runtime::autocomplete_usage::detect_draft_prefer_spanish(
        ctx.trimmed,
        &ai_sample,
        ctx.prefer_spanish,
    );
    let es_bonus: i32 = if effective_es { 12 } else { 0 };
    let en_bonus: i32 = if !effective_es { 12 } else { 0 };

    let mut candidates: Vec<(i32, String)> = Vec::new();

    if ctx.has_ai_turn {
        // 1. Direct reply candidates derived from assistant's questions & offered options.
        //    Reuse pre-computed `TurnPredictionIndex::reply_questions` when available (zero re-parse).
        if let Some(tidx) = turn_index {
            if !tidx.reply_questions.is_empty() {
                let has_numbered = tidx
                    .reply_questions
                    .iter()
                    .any(|(_, r)| r.starts_with("opción 1:") || r.starts_with("option 1:"));
                candidates.extend(tidx.reply_questions.iter().cloned());
                if has_numbered {
                    candidates.push((258 + es_bonus, "vamos con la opción 1".into()));
                    candidates.push((256 + es_bonus, "vamos con la opción 2".into()));
                    candidates.push((255 + es_bonus, "aplica ambas opciones".into()));
                    candidates.push((258 + en_bonus, "go with option 1".into()));
                    candidates.push((256 + en_bonus, "go with option 2".into()));
                    candidates.push((255 + en_bonus, "apply both options".into()));
                }
                candidates.push((252 + es_bonus, "sí, hazlo por favor".into()));
                candidates.push((250 + es_bonus, "sí, adelante y verifica".into()));
                candidates.push((248 + es_bonus, "no, mejor ".into()));
                candidates.push((252 + en_bonus, "yes, go ahead".into()));
                candidates.push((250 + en_bonus, "yes, apply it and verify".into()));
                candidates.push((248 + en_bonus, "no, instead ".into()));
            } else if ai_sample.contains('?') {
                candidates.push((252 + es_bonus, "sí, hazlo por favor".into()));
                candidates.push((250 + es_bonus, "sí, adelante y verifica".into()));
                candidates.push((248 + es_bonus, "no, mejor ".into()));
                candidates.push((252 + en_bonus, "yes, go ahead".into()));
                candidates.push((250 + en_bonus, "yes, apply it and verify".into()));
                candidates.push((248 + en_bonus, "no, instead ".into()));
            }
        } else {
            candidates.extend(extract_reply_questions_and_options(
                ctx.last_ai_markdown,
                es_bonus,
                en_bonus,
            ));
        }

        // 1b. Proposed plan / options confirmation.
        let proposed_plan = [
            "plan",
            "paso 1",
            "step 1",
            "propuesta",
            "proposal",
            "¿quieres",
            "would you like",
            "should i",
            "¿aplicamos",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if proposed_plan {
            candidates.push((254 + es_bonus, "sí, aplica los cambios".into()));
            candidates.push((254 + en_bonus, "yes, apply the changes".into()));
        }

        // 2. Error recovery follow-ups (explicit error turn, terminal build/test failure via
        //    `TurnPredictionIndex::has_error`, OR failure text in reply).
        let ai_mentions_error = [
            "error[e",
            "test result: failed",
            "compilation failed",
            "build failed",
            "falló",
            "errores de compilación",
            "traceback",
            "panicked at",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if ctx.has_error || turn_index.is_some_and(|t| t.has_error) || ai_mentions_error {
            for p in [
                "corrige este error y vuelve a verificar",
                "arregla los errores y verifica",
                "explica por qué ocurrió este error",
                "intenta resolverlo con otro enfoque",
                "muéstrame la causa raíz del error",
            ] {
                candidates.push((240 + es_bonus, p.to_string()));
            }
            for p in [
                "fix this error and verify again",
                "fix the errors and verify",
                "explain why this error happened",
                "try solving it with another approach",
                "show me the root cause of the error",
            ] {
                candidates.push((240 + en_bonus, p.to_string()));
            }
        }

        // 3. Unfinished task plan next step.
        if let Some(step) = ctx.next_plan_step {
            candidates.push((236 + es_bonus, format!("continúa con: {step}")));
            candidates.push((234 + es_bonus, format!("haz el siguiente paso: {step}")));
            candidates.push((230 + es_bonus, "termina los pasos pendientes".into()));
            candidates.push((236 + en_bonus, format!("continue with: {step}")));
            candidates.push((234 + en_bonus, format!("do the next step: {step}")));
            candidates.push((230 + en_bonus, "finish the remaining steps".into()));
        }

        // 4. Modified / diff files in the active chat.
        let primary_mod = ctx
            .modified_files
            .first()
            .map(String::as_str)
            .or_else(|| turn_index.and_then(|t| t.recent_files.first().map(String::as_str)));
        if let Some(first_mod) = primary_mod {
            let fname = first_mod.rsplit('/').next().unwrap_or(first_mod);
            for p in [
                format!("revisa los cambios en {fname}"),
                format!("ajusta {fname} para que "),
                format!("muéstrame el diff de {fname}"),
                format!("revierte los cambios en {fname}"),
                "corre los tests y sube los cambios".to_string(),
                "corre los tests para verificar los cambios".to_string(),
                "haz commit y push de estos cambios".to_string(),
                "compila e instala para probarlo".to_string(),
            ] {
                candidates.push((225 + es_bonus, p));
            }
            for p in [
                format!("review the changes in {fname}"),
                format!("adjust {fname} so that "),
                format!("show me the diff for {fname}"),
                format!("revert the changes in {fname}"),
                "run the tests and push the changes".to_string(),
                "run the tests to verify these changes".to_string(),
                "commit and push these changes".to_string(),
                "build and test the changes".to_string(),
            ] {
                candidates.push((225 + en_bonus, p));
            }
        } else if let Some(first_an) = ctx.analyzed_files.first() {
            // 5. Analyzed files (research/inspection turn without edits yet).
            let fname = first_an.rsplit('/').next().unwrap_or(first_an);
            for p in [
                format!("aplica los cambios en {fname}"),
                format!("explica cómo funciona {fname}"),
                format!("busca problemas en {fname}"),
                format!("refactoriza {fname} para "),
            ] {
                candidates.push((212 + es_bonus, p));
            }
            for p in [
                format!("apply the changes in {fname}"),
                format!("explain how {fname} works"),
                format!("check {fname} for issues"),
                format!("refactor {fname} to "),
            ] {
                candidates.push((212 + en_bonus, p));
            }
        }

        // 6. Topic-aware follow-ups derived from the assistant's latest response.
        let ui_topic = [
            "sidebar", "panel", "rounded", "glass", "layout", "botón", "boton", "button",
            "margen", "estilo", "color", "diseño", "css", "ui",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if ui_topic {
            for p in [
                "ajusta el diseño para que sea más coherente",
                "cambia el estilo y el espaciado de ",
                "hazlo más limpio y minimalista",
                "quita los elementos que sobran en ",
            ] {
                candidates.push((202 + es_bonus, p.to_string()));
            }
            for p in [
                "adjust the layout for better visual coherence",
                "refine the spacing and style of ",
                "make it cleaner and more minimal",
            ] {
                candidates.push((202 + en_bonus, p.to_string()));
            }
        }

        let git_topic = [
            "commit", "push", "pull request", "pr #", "branch", "cargo", "build", "merge",
        ]
        .iter()
        .any(|kw| ai_low.contains(kw));
        if git_topic {
            for p in [
                "haz commit y push al PR",
                "verifica que pasen todos los tests",
                "actualiza el pull request con estos cambios",
                "compila en release e instala la app",
            ] {
                candidates.push((202 + es_bonus, p.to_string()));
            }
            for p in [
                "commit and push to the PR",
                "verify all tests pass",
                "update the pull request with these changes",
                "build release and install the app",
            ] {
                candidates.push((202 + en_bonus, p.to_string()));
            }
        }

        // 7. General next-step follow-ups appropriate for any assistant response.
        for p in [
            "resume esto en 3 puntos clave",
            "profundiza más en ",
            "dame un ejemplo concreto",
            "hazlo más corto y directo",
            "aplica esto directamente",
            "qué alternativas tenemos para ",
            "optimiza esto para que ",
            "explícame paso a paso ",
            "agrega también ",
            "elimina ",
            "cambia ",
        ] {
            candidates.push((175 + es_bonus, p.to_string()));
        }
        for p in [
            "summarize this in 3 key points",
            "go deeper into ",
            "give me a concrete example",
            "make it shorter and more direct",
            "apply this directly",
            "what alternatives do we have for ",
            "optimize this so that ",
            "explain step by step ",
            "also add ",
            "remove ",
        ] {
            candidates.push((175 + en_bonus, p.to_string()));
        }
    } else if let Some(proj) = ctx.project_label {
        // Brand-new chat inside a project.
        for p in [
            format!("analiza la estructura de {proj}"),
            format!("busca en {proj} dónde se maneja "),
            format!("revisa los cambios pendientes en {proj}"),
            "ayúdame a implementar ".to_string(),
            "optimiza el rendimiento de ".to_string(),
        ] {
            candidates.push((182 + es_bonus, p));
        }
        for p in [
            format!("analyze the structure of {proj}"),
            format!("search {proj} for where "),
            format!("review pending changes in {proj}"),
            "help me implement ".to_string(),
            "optimize performance of ".to_string(),
        ] {
            candidates.push((182 + en_bonus, p));
        }
    } else {
        // Brand-new general / personal assistant chat.
        for p in [
            "ayúdame a redactar ",
            "resume este texto: ",
            "explícame de forma sencilla ",
            "haz un plan paso a paso para ",
        ] {
            candidates.push((172 + es_bonus, p.to_string()));
        }
        for p in [
            "help me draft ",
            "summarize this text: ",
            "explain simply ",
            "make a step-by-step plan for ",
        ] {
            candidates.push((172 + en_bonus, p.to_string()));
        }
    }

    let min_score_for_len = if trimmed_chars == 2 && ctx.has_ai_turn {
        248
    } else {
        0
    };
    let mut matched: Vec<(i32, String)> = Vec::new();
    for (score, phrase) in candidates {
        if score < min_score_for_len {
            continue;
        }
        if let Some(sfx) =
            match_contextual_phrase_suffix(&phrase, &folded_query, trimmed_chars, ctx.prior_user_folded)
        {
            matched.push((score, sfx));
        } else if let Some((ref lead_folded, lead_chars)) = lead_in_query
            && (lead_chars >= 3 || score >= 240)
            && let Some(sfx) = match_contextual_phrase_suffix(
                &phrase,
                lead_folded,
                lead_chars,
                ctx.prior_user_folded,
            )
        {
            matched.push((score - 4, sfx));
        }
    }
    matched.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen_sfx = HashSet::<String>::new();
    matched.retain(|(_, sfx)| seen_sfx.insert(sfx.to_ascii_lowercase()));
    matched
}

#[cfg(test)]
mod contextual_autocomplete_tests {
    use super::*;

    #[test]
    fn suggests_direct_reply_to_assistant_question_without_repeating_user_history() {
        let mut prior = HashSet::new();
        prior.insert("si, hazlo por favor".to_string());
        let ctx = ContextualAutocompleteInput {
            trimmed: "si",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "Cambios listos.\n¿Quieres que suba estos cambios al PR?",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("Cockpit"),
            prior_user_folded: &prior,
        };
        let got = build_contextual_ghost_suggestion(&ctx).expect("should suggest contextual reply");
        assert!(
            got.contains("suba estos cambios al PR"),
            "expected contextual PR reply, got: {got}"
        );
    }

    #[test]
    fn suggests_modified_file_followup_and_never_echoes_prior_user_prompt() {
        let mut prior = HashSet::new();
        prior.insert("revisa los cambios en sidebar.rs".to_string());
        let mods = vec!["crates/ui/src/app/sidebar.rs".to_string()];
        let ctx = ContextualAutocompleteInput {
            trimmed: "revisa",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "Actualicé `sidebar.rs` con tarjeta flotante.",
            has_error: false,
            next_plan_step: None,
            modified_files: &mods,
            analyzed_files: &[],
            project_label: Some("Cockpit"),
            prior_user_folded: &prior,
        };
        // Exact previously-sent prompt must be excluded.
        assert_ne!(
            build_contextual_ghost_suggestion(&ctx).as_deref(),
            Some(" los cambios en sidebar.rs")
        );

        let ctx_fresh = ContextualAutocompleteInput {
            trimmed: "ajus",
            prior_user_folded: &HashSet::new(),
            ..ctx
        };
        assert_eq!(
            build_contextual_ghost_suggestion(&ctx_fresh).as_deref(),
            Some("ta sidebar.rs para que ")
        );
    }

    #[test]
    fn suggests_error_fix_and_backtick_tokens() {
        let ctx = ContextualAutocompleteInput {
            trimmed: "corr",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "Falló `render_right_panel` al compilar.",
            has_error: true,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: None,
            prior_user_folded: &HashSet::new(),
        };
        assert_eq!(
            build_contextual_ghost_suggestion(&ctx).as_deref(),
            Some("ige este error y vuelve a verificar")
        );
        let tokens = extract_backtick_tokens(ctx.last_ai_markdown);
        assert!(tokens.contains(&"render_right_panel".to_string()));
    }

    #[test]
    fn suggests_numbered_options_from_assistant_reply() {
        let ctx = ContextualAutocompleteInput {
            trimmed: "opc",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "¿Cuál prefieres?\n1. Flotar con margen\n2. Overlay encima",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: None,
            prior_user_folded: &HashSet::new(),
        };
        assert_eq!(
            build_contextual_ghost_suggestion(&ctx).as_deref(),
            Some("ión 1: Flotar con margen")
        );
    }

    #[test]
    fn pipeline_prioritizes_prefix_then_files_then_similar_then_markov_then_contextual() {
        let now = 1_800_000_000u64;
        let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
        for _ in 0..3 {
            usage.record_phrase_at("revisa los errores y corre los tests", "/proj/app", now - 20);
        }
        for _ in 0..2 {
            usage.record_phrase_at("compila el proyecto en release ahora", "/proj/app", now - 10);
        }

        let ws_files = vec![
            "crates/ui/src/app/sidebar.rs".to_string(),
            "crates/ui/src/app/autocomplete.rs".to_string(),
        ];
        let empty_prior = HashSet::new();

        // (a) Exact / accent-folded prefix match from AutocompleteUsage
        let ctx_a = ContextualAutocompleteInput {
            trimmed: "revisa los",
            prefer_spanish: true,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_a = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "revisa los",
            trimmed: "revisa los",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_a,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_a.as_deref(), Some(" errores y corre los tests"));

        // (b) Contextual workspace file completion after cue word ("edita " + 2 chars)
        let ctx_b = ContextualAutocompleteInput {
            trimmed: "edita au",
            ..ctx_a
        };
        let got_b = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "edita au",
            trimmed: "edita au",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_b,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_b.as_deref(), Some("tocomplete.rs"));

        // (c) Similar-prompt continuation (skipped word "los")
        let ctx_c = ContextualAutocompleteInput {
            trimmed: "revisa errores",
            ..ctx_a
        };
        let got_c = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "revisa errores",
            trimmed: "revisa errores",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_c,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_c.as_deref(), Some(" y corre los tests"));

        // (d) Learned personal Markov next-word prediction after trailing space
        let ctx_d = ContextualAutocompleteInput {
            trimmed: "por favor compila ",
            ..ctx_a
        };
        let got_d = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "por favor compila ",
            trimmed: "por favor compila ",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_d,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_d.as_deref(), Some("el proyecto en release"));

        // (e) Context-aware next-action prediction from build/test errors & proposed plans
        let ctx_err = ContextualAutocompleteInput {
            trimmed: "arr",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "cargo test terminó con test result: FAILED (2 errors).",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_err = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "arr",
            trimmed: "arr",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_err,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_err.as_deref(), Some("egla los errores y verifica"));

        let ctx_plan = ContextualAutocompleteInput {
            trimmed: "sí, ap",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "Propuesta de plan:\nPaso 1: actualizar parser.",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_plan = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "sí, ap",
            trimmed: "sí, ap",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_plan,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_plan.as_deref(), Some("lica los cambios"));

        // (f) Contextual reply to active AI question beats one-off history from another project
        let mut noisy_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
        noisy_usage.record_phrase_at(
            "si necesito tener todo ese listo para inertia",
            "/proj/other-inertia",
            now - 30,
        );
        let ctx_q = ContextualAutocompleteInput {
            trimmed: "si ",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "¿Quieres que arregle ota.rs y lo suba?",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_q = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "si ",
            trimmed: "si ",
            usage: &noisy_usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_q,
            turn_index: None,
            entity_index: None,
        });
        assert!(
            got_q.as_deref().is_some_and(|s| !s.contains("inertia")),
            "contextual AI reply must beat other-project one-off: {got_q:?}"
        );

        // (g) Trailing-preposition recent-file injection ("arregla el bug en " / "fix the bug in ")
        let mod_files = vec!["crates/runtime/src/updater/ota.rs".to_string()];
        let ctx_file = ContextualAutocompleteInput {
            trimmed: "arregla el bug en ",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "Revisé ota.rs.",
            has_error: false,
            next_plan_step: None,
            modified_files: &mod_files,
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_file = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "arregla el bug en ",
            trimmed: "arregla el bug en ",
            usage: &noisy_usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_file,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_file.as_deref(), Some("ota.rs"));

        // (h) Mid-sentence bilingual clause & live conversation word completion
        let ctx_mid = ContextualAutocompleteInput {
            trimmed: "hola, necesito que ",
            prefer_spanish: true,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_mid = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "hola, necesito que ",
            trimmed: "hola, necesito que ",
            usage: &noisy_usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &ws_files,
            contextual: &ctx_mid,
            turn_index: None,
            entity_index: None,
        });
        assert_eq!(got_mid.as_deref(), Some("revises y arregles esto"));
    }

    #[test]
    fn flicker_free_prefix_trimming_advances_ghost_on_exact_case_and_accent_match() {
        // Exact char match
        assert_eq!(
            advance_inline_ghost_on_typing("revisa ", "revisa l", 8, "los cambios"),
            Some("os cambios".to_string())
        );
        // Case-insensitive match
        assert_eq!(
            advance_inline_ghost_on_typing("fix ", "fix T", 5, "the error"),
            Some("he error".to_string())
        );
        // Accent-folded UTF-8 match (typing 'o' matches 'ó' without mid-char panic)
        assert_eq!(
            advance_inline_ghost_on_typing("opci", "opcio", 5, "ón 1: Flotar"),
            Some("n 1: Flotar".to_string())
        );
        // Completing the full ghost returns Some("") so caller recomputes next suggestion
        assert_eq!(
            advance_inline_ghost_on_typing("revisa ", "revisa todo", 11, "todo"),
            Some(String::new())
        );
        // Multiline prompt at end of first line
        assert_eq!(
            advance_inline_ghost_on_typing("fix \nsecond", "fix t\nsecond", 5, "the bug"),
            Some("he bug".to_string())
        );
        // Diverging input returns None so caller recomputes
        assert_eq!(
            advance_inline_ghost_on_typing("revisa ", "revisa x", 8, "los cambios"),
            None
        );
    }

    #[test]
    fn cold_start_es_en_and_curated_fallback_lowest_priority() {
        let now = 1_800_000_000u64;
        let empty_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
        let empty_prior = HashSet::new();

        // Cold-start ES (no prior turns, no usage): 1 word + space & 2-char partial word
        let ctx_es_space = ContextualAutocompleteInput {
            trimmed: "corrige ",
            prefer_spanish: true,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };
        let got_es = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "corrige ",
            trimmed: "corrige ",
            usage: &empty_usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx_es_space,
            turn_index: None,
            entity_index: None,
        })
        .expect("cold-start ES after 1 word + space should suggest curated continuation");
        assert!(!got_es.starts_with(' '), "must not introduce double space: {got_es:?}");

        // Cold-start EN (no prior turns, no usage): 2-char partial word
        let ctx_en_part = ContextualAutocompleteInput {
            trimmed: "fi",
            prefer_spanish: false,
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: None,
            prior_user_folded: &empty_prior,
        };
        let got_en = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "fi",
            trimmed: "fi",
            usage: &empty_usage,
            active_project_dir: "",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx_en_part,
            turn_index: None,
            entity_index: None,
        })
        .expect("cold-start EN 2-char partial word should suggest curated continuation");
        assert!(got_en.starts_with("x "), "got: {got_en}");

        // AutocompleteUsage must override curated fallback
        let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
        usage.record_phrase_at("corrige el parser custom de cockpit", "/proj/app", now - 5);
        let got_override = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "corrige ",
            trimmed: "corrige ",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx_es_space,
            turn_index: None,
            entity_index: None,
        })
        .expect("usage should override curated fallback");
        assert_eq!(got_override, "el parser custom de cockpit");
    }

    #[test]
    fn accept_full_and_word_prevent_double_spaces_and_accent_mid_word_cuts() {
        // Tab full accept: trailing space in draft + leading space in ghost -> single space
        let (next, cursor) = apply_inline_ghost_full("revisa ", 7, " los cambios");
        assert_eq!(next, "revisa los cambios");
        assert_eq!(cursor, next.len());

        // Tab full accept in middle of text before space -> no double space
        let (next_mid, _) = apply_inline_ghost_full("revisa  ahora", 7, " rápido ");
        assert_eq!(next_mid, "revisa rápido ahora");

        // Ctrl+Right word accept with Spanish accents: never splits accented word mid-word
        let (w1, c1, r1) = apply_inline_ghost_word("op", 2, "ción rápida y útil");
        assert_eq!(w1, "opción ");
        assert_eq!(c1, "opción ".len());
        assert_eq!(r1, "rápida y útil");

        let (w2, c2, r2) = apply_inline_ghost_word(&w1, c1, &r1);
        assert_eq!(w2, "opción rápida ");
        assert_eq!(c2, "opción rápida ".len());
        assert_eq!(r2, "y útil");

        // Ctrl+Right with leading space in ghost when draft already ends with space -> no double space
        let (w_sp, _, r_sp) = apply_inline_ghost_word("revisa ", 7, "  código español");
        assert_eq!(w_sp, "revisa código ");
        assert_eq!(r_sp, "español");

        // Non-char-boundary cursor index clamps safely on multi-byte UTF-8
        let (safe_next, safe_cur) = apply_inline_ghost_full("añ", 2, "ade tests");
        assert!(safe_next.is_char_boundary(safe_cur));
    }

    #[test]
    fn bilingual_english_draft_in_spanish_ui_suggests_english_without_contamination() {
        use orchestrator_runtime::autocomplete_usage::{
            AutocompleteUsage, detect_draft_prefer_spanish,
        };
        let now = 1_800_000_000u64;
        let empty_usage = AutocompleteUsage::default();
        let empty_prior = HashSet::new();

        // English draft inside Spanish UI -> auto-switches to English
        assert!(!detect_draft_prefer_spanish("please fix the ", "", true));
        assert!(!detect_draft_prefer_spanish("review ", "", true));
        assert!(detect_draft_prefer_spanish("revisa ", "", false));
        assert!(detect_draft_prefer_spanish("qué pasó", "", false));

        // 2-char cue word & English draft in Spanish UI produces English completion
        let ctx_en_in_es = ContextualAutocompleteInput {
            trimmed: "please fix ",
            prefer_spanish: detect_draft_prefer_spanish("please fix ", "", true),
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("cockpit"),
            prior_user_folded: &empty_prior,
        };
        let got = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "please fix ",
            trimmed: "please fix ",
            usage: &empty_usage,
            active_project_dir: "/proj/cockpit",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx_en_in_es,
            turn_index: None,
            entity_index: None,
        })
        .expect("English polite prefix must yield an English completion");
        assert!(
            got.is_ascii(),
            "expected clean English completion for English draft, got: {got:?}"
        );

        // Spanish draft inside English UI -> auto-switches to Spanish
        let ctx_es_in_en = ContextualAutocompleteInput {
            trimmed: "por favor revisa ",
            prefer_spanish: detect_draft_prefer_spanish("por favor revisa ", "", false),
            has_ai_turn: false,
            last_ai_markdown: "",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("cockpit"),
            prior_user_folded: &empty_prior,
        };
        let got_es = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "por favor revisa ",
            trimmed: "por favor revisa ",
            usage: &empty_usage,
            active_project_dir: "/proj/cockpit",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx_es_in_en,
            turn_index: None,
            entity_index: None,
        })
        .expect("Spanish polite prefix must yield a Spanish completion");
        assert!(
            got_es.contains("cambio") || got_es.contains("test") || got_es.contains("error") || got_es.contains("código"),
            "expected Spanish completion for Spanish draft, got: {got_es:?}"
        );
    }

    #[test]
    fn inline_ghost_predicts_repos_projects_skills_branches_and_bridges_cue_and_freeform() {
        use orchestrator_runtime::predictive::{EntityKind, MentionEntity, WorkspaceEntityIndex};

        let now = 1_800_000_000u64;
        let empty_usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
        let empty_prior = HashSet::new();
        let entity_index = WorkspaceEntityIndex {
            entities: vec![
                MentionEntity {
                    kind: EntityKind::Repo,
                    id: "orchestrator-runtime".into(),
                    label: "orchestrator-runtime".into(),
                    detail: "crate · crates/runtime".into(),
                    path_or_ref: "crates/runtime".into(),
                    aliases: vec!["runtime".into()],
                    boost: 42,
                },
                MentionEntity {
                    kind: EntityKind::Project,
                    id: "inertia-engine".into(),
                    label: "inertia-engine".into(),
                    detail: "~/dev/inertia-engine".into(),
                    path_or_ref: "/dev/inertia-engine".into(),
                    aliases: vec![],
                    boost: 48,
                },
                MentionEntity {
                    kind: EntityKind::Skill,
                    id: "caveman".into(),
                    label: "caveman".into(),
                    detail: "Terse caveman voice".into(),
                    path_or_ref: "caveman".into(),
                    aliases: vec!["brief".into()],
                    boost: 38,
                },
                MentionEntity {
                    kind: EntityKind::Branch,
                    id: "feat/predictive-ui".into(),
                    label: "feat/predictive-ui".into(),
                    detail: "git branch".into(),
                    path_or_ref: "feat/predictive-ui".into(),
                    aliases: vec![],
                    boost: 24,
                },
                MentionEntity {
                    kind: EntityKind::Bridge,
                    id: "roblox-studio".into(),
                    label: "Roblox Studio".into(),
                    detail: "Code & 3D · StudioMCP".into(),
                    path_or_ref: "roblox-studio".into(),
                    aliases: vec!["Roblox Studio".into()],
                    boost: 22,
                },
            ],
            repo_commands: vec!["cargo test -p orchestrator-ui".into()],
        };

        let run = |line: &str| {
            let ctx = ContextualAutocompleteInput {
                trimmed: line.trim_start(),
                prefer_spanish: true,
                has_ai_turn: false,
                last_ai_markdown: "",
                has_error: false,
                next_plan_step: None,
                modified_files: &[],
                analyzed_files: &[],
                project_label: Some("cockpit"),
                prior_user_folded: &empty_prior,
            };
            predict_ghost_suggestion_pipeline(&GhostPredictionInput {
                current_line: line,
                trimmed: line.trim_start(),
                usage: &empty_usage,
                active_project_dir: "/proj/cockpit",
                now_secs: now,
                thread_user_phrases: &[],
                workspace_files: &[],
                contextual: &ctx,
                turn_index: None,
                entity_index: Some(&entity_index),
            })
        };

        // Cue-based entity suggestions (pinned Project boost=48 vs Repo boost=42)
        assert_eq!(run("en el proyecto ").as_deref(), Some("inertia-engine"));
        assert_eq!(run("en el repo orch").as_deref(), Some("estrator-runtime"));
        assert_eq!(run("usa la skill ").as_deref(), Some("caveman"));
        assert_eq!(run("en la rama ").as_deref(), Some("feat/predictive-ui"));
        assert_eq!(run("activa el mcp ").as_deref(), Some("roblox-studio"));

        // Free-form distinctive entity completion (without explicit cue)
        assert_eq!(run("revisa orchestrator-r").as_deref(), Some("untime"));
        assert_eq!(run("abre inertia-e").as_deref(), Some("ngine"));
        assert_eq!(run("modo cave").as_deref(), Some("man"));
        assert_eq!(run("conecta roblox-st").as_deref(), Some("udio"));
    }

    #[test]
    fn dynamic_slash_skill_pin_and_preset_ghost_completion() {
        let skills = ["caveman", "token-saver", "plan-first"];
        let presets = ["audit-free", "hard-arch", "roblox-playtest"];
        let files = ["crates/ui/src/app/thread_manage.rs", "crates/ui/src/app/state.rs"];
        let peers = ["Workstation-RTX", "MacBook-Pro"];
        let models = ["anthropic/claude-sonnet-5-5", "opencode/big-pickle"];

        // Dynamic `/skill pin ` / `/skill unpin ` / `/skill mute `
        assert_eq!(
            complete_slash_ghost_arg("/skill pin ", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("caveman")
        );
        assert_eq!(
            complete_slash_ghost_arg("/skill pin tok", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("en-saver")
        );
        assert_eq!(
            complete_slash_ghost_arg("/skill mute pl", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("an-first")
        );

        // Dynamic `/preset `
        assert_eq!(
            complete_slash_ghost_arg("/preset ", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("audit-free")
        );
        assert_eq!(
            complete_slash_ghost_arg("/preset rob", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("lox-playtest")
        );

        // Dynamic `/citar ` and `/offload `
        assert_eq!(
            complete_slash_ghost_arg("/citar thr", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("ead_manage.rs")
        );
        assert_eq!(
            complete_slash_ghost_arg("/offload mac", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("Book-Pro")
        );

        // Expanded static slash commands
        assert_eq!(
            complete_slash_ghost_arg("/canva sc", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("affold ")
        );
        assert_eq!(
            complete_slash_ghost_arg("/skill p", &skills, &presets, &files, &peers, &models)
                .as_deref(),
            Some("in ")
        );
    }

    #[test]
    fn suppressed_top_candidate_falls_back_cleanly_to_next_best_scored_candidate() {
        let now = 1_800_000_000u64;
        let mut usage = orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default();
        // Record a repeated #1 habit that beats contextual follow-up.
        for _ in 0..3 {
            usage.record_phrase_at("corrige el parser custom de cockpit", "/proj/app", now - 10);
        }
        let empty_prior = HashSet::new();
        let turn_idx = orchestrator_runtime::predictive::TurnPredictionIndex::build(
            &orchestrator_runtime::predictive::TurnPredictionInput {
                last_ai_markdown: "Intenté compilar el módulo.".into(),
                terminal_tail: "error[E0425]: cannot find value `foo`".into(),
                diff_files: vec!["crates/ui/src/app/state.rs".into()],
                prefer_spanish_ui: true,
                ..Default::default()
            },
        );
        let ctx = ContextualAutocompleteInput {
            trimmed: "corr",
            prefer_spanish: true,
            has_ai_turn: true,
            last_ai_markdown: "Intenté compilar el módulo.",
            has_error: false,
            next_plan_step: None,
            modified_files: &[],
            analyzed_files: &[],
            project_label: Some("app"),
            prior_user_folded: &empty_prior,
        };

        // Before dismissal: personal habit #1 wins.
        let top = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "corr",
            trimmed: "corr",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx,
            turn_index: Some(&turn_idx),
            entity_index: None,
        });
        assert_eq!(top.as_deref(), Some("ige el parser custom de cockpit"));

        // Dismiss #1 twice to trigger suppression -> must fall back cleanly to #2 (terminal-error contextual)!
        usage.record_dismiss("corr", "ige el parser custom de cockpit");
        usage.record_dismiss("corr", "ige el parser custom de cockpit");
        assert!(usage.is_suggestion_suppressed("corr", "ige el parser custom de cockpit"));

        let fallback = predict_ghost_suggestion_pipeline(&GhostPredictionInput {
            current_line: "corr",
            trimmed: "corr",
            usage: &usage,
            active_project_dir: "/proj/app",
            now_secs: now,
            thread_user_phrases: &[],
            workspace_files: &[],
            contextual: &ctx,
            turn_index: Some(&turn_idx),
            entity_index: None,
        });
        assert_eq!(
            fallback.as_deref(),
            Some("ige este error y vuelve a verificar"),
            "suppressed #1 must fall back to #2 terminal-error contextual candidate"
        );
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

/// Pure helper: moves `dragged_id` to the visual position of `target_id` in `threads`
/// (before target when dragging upwards, after target when dragging downwards).
pub(in crate::app) fn reorder_thread_in_vec(
    threads: &mut Vec<ChatThread>,
    dragged_id: ThreadId,
    target_id: ThreadId,
) -> bool {
    if dragged_id == target_id {
        return false;
    }
    let Some(from_idx) = threads.iter().position(|t| t.id == dragged_id) else {
        return false;
    };
    let Some(to_idx) = threads.iter().position(|t| t.id == target_id) else {
        return false;
    };
    if from_idx == to_idx {
        return false;
    }
    let item = threads.remove(from_idx);
    threads.insert(to_idx, item);
    true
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
