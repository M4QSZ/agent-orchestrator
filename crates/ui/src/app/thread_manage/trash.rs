use super::*;

impl AgentCockpitApp {
    /// Mueve un chat a la papelera (recuperable durante 15 días antes de purgarse).
    pub(in crate::app) fn delete_thread(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        self.trash_thread_without_snapshot(thread_id);
        orchestrator_runtime::ui_sounds::play(
            orchestrator_runtime::ui_sounds::SoundCue::ItemTrash,
        );
        self.sync_tray_attention_badge();
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn trash_thread_without_snapshot(&mut self, thread_id: ThreadId) {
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
        if restored_dir.is_some() {
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::ItemRestore,
            );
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
}
