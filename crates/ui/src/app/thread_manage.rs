//! Gestión y orden de hilos. Los submódulos agrupan las acciones de tareas, historial y autocompletado.

use super::*;
use crate::app::state::PredictionIndexKey;

use orchestrator_runtime::workspace_state::TodoItem;

mod autocomplete;
mod autocomplete_ghost;
mod candidates;
mod context;
#[cfg(test)]
mod contextual_autocomplete_tests;
mod gboard;
mod ghost_targets;
mod history;
mod matching;
mod pipeline;
mod prediction;
mod slash_ghost;
mod suggestions;
mod todos;
mod trash;
mod vocab_slash;
mod workspace_index;

use autocomplete_ghost::inline_ghost_for_autocomplete;
#[cfg(test)]
use candidates::build_contextual_ghost_suggestion;
use candidates::build_contextual_ghost_candidates;
use context::{
    ContextualAutocompleteInput,
    extract_backtick_tokens,
    extract_reply_questions_and_options,
    first_unfinished_plan_step,
};
pub(in crate::app) use gboard::LastAutocorrect;
pub(in crate::app) use ghost_targets::GhostTarget;
pub(in crate::app) use matching::{
    fuzzy_match_score,
    strip_prefix_case_insensitive,
    strip_prefix_case_insensitive_suffix,
};
use matching::is_prefixed_at_entity_query;
#[cfg(test)]
use slash_ghost::complete_slash_ghost_arg;
use slash_ghost::{SlashGhostContext, complete_slash_ghost_arg_rich};
use pipeline::{
    GhostPredictionInput, has_code_or_file_intent, is_file_action_cue_word,
    is_file_connector_word, predict_ghost_suggestion_detailed,
};
#[cfg(test)]
use pipeline::predict_ghost_suggestion_pipeline;
use suggestions::clamp_char_boundary;
pub(in crate::app) use suggestions::advance_inline_ghost_on_typing;
#[cfg(test)]
use suggestions::{apply_inline_ghost_full, apply_inline_ghost_word};
pub(in crate::app) use todos::{TodoUndo, todo_belongs_to_project};

impl AgentCockpitApp {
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
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::ItemPin,
            );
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
        orchestrator_runtime::ui_sounds::play(if archived {
            orchestrator_runtime::ui_sounds::SoundCue::ItemTrash
        } else {
            orchestrator_runtime::ui_sounds::SoundCue::ItemRestore
        });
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
                orchestrator_runtime::ui_sounds::play(
                    orchestrator_runtime::ui_sounds::SoundCue::ItemDrop,
                );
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
            orchestrator_runtime::ui_sounds::play(
                orchestrator_runtime::ui_sounds::SoundCue::ItemDrop,
            );
            self.save_workspace_snapshot();
            cx.notify();
        }
    }
}

impl AgentCockpitApp {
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
