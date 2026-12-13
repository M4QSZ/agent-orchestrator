//! Explicit edits to the visible history. Never use the thread trash path here:
//! it also removes project state, saved rules and the thread identity.
use super::*;
use crate::i18n::t;
use std::ops::Range;

// The preview controls disappear before the native prompt opens. Give it a
// stable return target instead of a handle owned by the disappearing menu.
fn prepare_history_focus(rail: &gpui::FocusHandle, window: &mut Window, cx: &mut gpui::App) -> bool {
    let from_rail = rail.contains_focused(window, cx);
    if from_rail {
        window.focus(rail, cx);
    }
    from_rail
}

fn restore_history_focus(
    rail: &gpui::FocusHandle,
    composer: &gpui::FocusHandle,
    from_rail: bool,
    has_exchanges: bool,
    accepted: bool,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    if accepted && !has_exchanges {
        window.focus(composer, cx);
    } else if from_rail && has_exchanges {
        window.focus(rail, cx);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum HistoryTarget {
    Exchange(usize),
    Selected(HashSet<usize>),
    Conversation,
}

/// Independent of the hovered bucket and the scroll position.
#[derive(Default)]
pub(super) struct TimelineSelection {
    owner: Option<ThreadId>,
    ids: HashSet<usize>,
    revision: u64,
}

impl TimelineSelection {
    pub(super) fn reset(&mut self) {
        self.owner = None;
        self.ids.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.owner.is_none()
    }

    pub(super) fn begin(&mut self, id: ThreadId) {
        self.reset();
        self.owner = Some(id);
    }

    pub(super) fn ids_for(&self, id: ThreadId) -> Option<&HashSet<usize>> {
        (self.owner == Some(id)).then_some(&self.ids)
    }

    fn toggle(&mut self, id: ThreadId, turn: usize) {
        if self.owner != Some(id) {
            self.reset();
            self.owner = Some(id);
        }
        if !self.ids.insert(turn) {
            self.ids.remove(&turn);
        }
        self.revision = self.revision.wrapping_add(1);
    }

    fn allows(&self, id: ThreadId, target: &HistoryTarget) -> bool {
        match target {
            HistoryTarget::Selected(ids) => !ids.is_empty() && self.ids_for(id) == Some(ids),
            _ => self.is_empty(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EditPlan {
    // Revalidate the exact order, roles and star state after the prompt. A
    // timeline bucket or a scroll offset is never a deletion identifier.
    rows: Vec<(usize, bool, bool)>,
    remove: Vec<Range<usize>>,
    content_hash: u64,
}

impl EditPlan {
    fn new(rows: Vec<(usize, bool, bool)>, target: HistoryTarget) -> Option<Self> {
        let mut seen = HashSet::with_capacity(rows.len());
        if rows.iter().any(|row| !seen.insert(row.0)) {
            return None;
        }
        let mut remove = Vec::new();
        let mut start = 0;
        for end in 1..=rows.len() {
            if end < rows.len() && !rows[end].1 {
                continue;
            }
            let matches = match &target {
                HistoryTarget::Conversation => true,
                HistoryTarget::Exchange(id) => rows[start].1 && rows[start].0 == *id,
                HistoryTarget::Selected(ids) => rows[start].1 && ids.contains(&rows[start].0),
            };
            if matches && !rows[start..end].iter().any(|row| row.2) {
                remove.push(start..end);
            }
            start = end;
        }
        // A missing, protected or non-user ID invalidates the entire batch.
        if let HistoryTarget::Selected(ids) = target
            && remove.len() != ids.len()
        {
            return None;
        }
        (!remove.is_empty()).then_some(Self { rows, remove, content_hash: 0 })
    }

    fn for_thread(thread: &ChatThread, target: &HistoryTarget) -> Option<Self> {
        if thread.history_busy() {
            return None;
        }
        let mut plan = Self::new(
            thread
                .turns
                .iter()
                .map(|v| (v.id, v.is_user, v.starred))
                .collect(),
            target.clone(),
        )?;
        // Imports can replace a message without changing its ID or position.
        use std::hash::{Hash as _, Hasher as _};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        thread.id.hash(&mut hash);
        thread.is_assistant_bot.hash(&mut hash);
        for range in &plan.remove {
            for turn in &thread.turns[range.clone()] {
                turn.user_text.hash(&mut hash);
                turn.markdown_text.hash(&mut hash);
                turn.error_text.hash(&mut hash);
                for attachment in &turn.attachments {
                    attachment.path.hash(&mut hash);
                }
            }
        }
        plan.content_hash = hash.finish();
        Some(plan)
    }
}

impl ChatThread {
    pub(super) fn history_busy(&self) -> bool {
        self.is_trashed()
            || self.should_enqueue_message()
            || self.interrupting
            || self.anchor_refresh_in_flight
            || self.marathon.as_ref().is_some_and(|m| m.active)
            || self.turns.iter().any(|turn| turn.status.is_active())
    }

    pub(super) fn only_protected_history(&self) -> bool {
        let mut protected = false;
        for (index, turn) in self.turns.iter().enumerate() {
            if index != 0 && turn.is_user {
                if !protected {
                    return false;
                }
                protected = false;
            }
            protected |= turn.starred;
        }
        self.turns.is_empty() || protected
    }

    // A cleared transcript cannot supply the usual rebase handoff. Reuse the
    // saved semantic anchor as prior context, never a hidden copy of deleted rows.
    pub(super) fn retained_history_memory(&self) -> Capsule {
        let Some(anchor) = self.compaction_anchor.as_ref().filter(|a| !a.is_empty()) else {
            return Capsule::default();
        };
        let mut notes = String::new();
        for (label, items) in [
            ("DECISIONS", &anchor.decisions),
            ("DEAD_ENDS", &anchor.dead_ends),
            ("OPEN_TASKS", &anchor.open_tasks),
        ] {
            if !items.is_empty() {
                notes.push_str(&format!("{label}: {}\n", items.join(" | ")));
            }
        }
        compact_context::build(
            &[HistoryTurn { user: false, text: &notes, error: None, edited_file: None }],
            0,
            "",
        )
    }

    fn remember_before_clear(&mut self, plan: &EditPlan) {
        let mut memory = self.compaction_anchor.take().unwrap_or_default();
        // Only a confirmed full clear may add notes. A batch deletion must
        // never turn individual deleted messages into persistent notes.
        let synced = memory.synced_turns;
        memory.remember_before_clear(plan.remove.iter().rev().flat_map(|range| range.clone().rev())
            .take_while(|ix| *ix >= synced).filter_map(|ix| {
                let turn = &self.turns[ix];
                if turn.error_text.is_some() { return None; }
                Some((turn.is_user, if turn.is_user { turn.user_text.as_str() } else { turn.markdown_text.as_str() }))
            }));
        if !memory.is_empty() {
            memory.synced_turns = self.turns.len();
            self.compaction_anchor = Some(memory);
        }
    }

    fn apply_history_edit(&mut self, plan: &EditPlan) -> HashSet<usize> {
        let mut removed = HashSet::new();
        let mut ranges = plan.remove.iter().peekable();
        let mut index = 0;
        self.turns.retain(|turn| {
            let i = index;
            index += 1;
            if ranges.peek().is_some_and(|r| r.end <= i) {
                ranges.next();
            }
            if ranges.peek().is_some_and(|r| r.contains(&i)) {
                removed.insert(turn.id);
                false
            } else {
                true
            }
        });
        // Continuing a pre-edit CLI session would silently restore removed context.
        self.cli_sessions = Default::default();
        self.cli_synced_turns = [0; 4];
        self.cli_epoch_start = [0; 4];
        self.cli_epoch_lean = [false; 4];
        self.active_turn_ix = None;
        self.epoch_base_sha = None;
        // Its cursor counts surviving rows in the original synchronized prefix.
        if let Some(anchor) = &mut self.compaction_anchor {
            let old = anchor.synced_turns.min(plan.rows.len());
            let removed_before = plan.remove.iter()
                .map(|r| r.end.min(old).saturating_sub(r.start))
                .sum::<usize>();
            anchor.synced_turns = old - removed_before;
        }
        self.compact_pending = false;
        self.needs_attention = None;
        self.attention_dismissed_turns = None;
        self.action_plan = self.turns.last().and_then(|t| t.task_plan.clone());
        self.marathon = None;
        self.auto_resume_prompt = None;
        self.refresh_cached_images();
        removed
    }
}

pub(super) fn preview(turn: &ChatTurn) -> String {
    let first = turn
        .user_text
        .split("\n\n[Adjuntos:")
        .next()
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_else(|| t("Attachment", "Adjunto"));
    clip_chars(first, 110)
}

impl AgentCockpitApp {
    pub(super) fn toggle_timeline_exchange(&mut self, id: ThreadId, turn: usize, cx: &mut Context<Self>) {
        if self.simple_mode || !self.chat_timeline_open || self.project_hub_dir.is_some() {
            return;
        }
        let Some(thread) = self.active_thread_ref().filter(|th| th.id == id) else {
            return;
        };
        if self.timeline_selection.ids_for(id).is_some_and(|ids| ids.contains(&turn))
            || EditPlan::for_thread(thread, &HistoryTarget::Exchange(turn)).is_some()
        {
            self.timeline_selection.toggle(id, turn);
            cx.notify();
        }
    }

    fn history_edit_thread(&self, id: ThreadId, target: &HistoryTarget) -> Option<&ChatThread> {
        if self.active_thread != Some(id) || self.project_hub_dir.is_some()
            || !self.timeline_selection.allows(id, target)
            || (!matches!(target, HistoryTarget::Conversation)
                && (self.simple_mode || !self.chat_timeline_open || self.split_thread.is_some()))
        {
            return None;
        }
        let mut candidates = self.threads.iter().filter(|th| th.id == id);
        let thread = candidates.next()?;
        candidates.next().is_none().then_some(thread)
    }

    pub(super) fn confirm_history_edit(
        &mut self,
        id: ThreadId,
        target: HistoryTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(th) = self.history_edit_thread(id, &target) else {
            return;
        };
        let Some(plan) = EditPlan::for_thread(th, &target) else {
            self.attach_notice = Some(
                if th.history_busy() {
                    t(
                        "Wait for the chat and its queue to finish.",
                        "Espera a que terminen el chat y su cola.",
                    )
                } else if matches!(&target, HistoryTarget::Selected(_)) {
                    t(
                        "Selection changed or protected. Nothing was deleted. Deselect and try again.",
                        "La selección cambió o está protegida. No se borró nada. Desmarca y vuelve a intentarlo.",
                    )
                } else {
                    t(
                        "No unstarred exchanges to delete.",
                        "No hay intercambios sin destacar para borrar.",
                    )
                }
                .into(),
            );
            cx.notify();
            return;
        };
        let (title, action, detail) = match &target {
            HistoryTarget::Exchange(_) => (
                t("Delete this exchange?", "¿Eliminar este intercambio?"),
                t("Delete exchange", "Eliminar intercambio"),
                format!(
                    "{}\n\n{}",
                    preview(&th.turns[plan.remove[0].start]),
                    t(
                        "The prompt and all its replies will be deleted. Saved memory and your draft are kept. This cannot be undone.",
                        "Se borrarán el mensaje y sus respuestas. Se conservan la memoria y el borrador. No se puede deshacer."
                    )
                ),
            ),
            HistoryTarget::Selected(_) => {
                let count = plan.remove.len();
                let mut positions = Vec::with_capacity(count);
                let mut ranges = plan.remove.iter().peekable();
                let mut number = 0;
                for (ix, turn) in th.turns.iter().enumerate() {
                    if turn.is_user {
                        number += 1;
                    }
                    if ranges.peek().is_some_and(|r| r.start == ix) {
                        positions.push(format!("#{number}"));
                        ranges.next();
                    }
                }
                (
                    t("Delete only the selected exchanges?", "¿Eliminar solo los intercambios seleccionados?"),
                    t("Delete selection", "Eliminar selección"),
                    format!(
                        "{}\n{} ({count}): {}\n\n{}",
                        clip_chars(&th.title, 60),
                        t("Selected", "Selección"),
                        positions.join(", "),
                        t(
                            "Only these prompts and all their replies will be deleted. Other exchanges, stars, memory and drafts are kept. This cannot be undone.",
                            "Se borrarán solo estos mensajes y todas sus respuestas. Se conservan los demás intercambios, destacados, memoria y borradores. No se puede deshacer."
                        )
                    ),
                )
            }
            HistoryTarget::Conversation => (
                t("Clear this conversation?", "¿Vaciar esta conversación?"),
                t("Clear conversation", "Vaciar conversación"),
                format!(
                    "{} · {}\n\n{}",
                    clip_chars(&th.title, 60),
                    if plan.remove.len() == 1 {
                        t("1 exchange will be deleted.", "Se borrará 1 intercambio.").to_owned()
                    } else if self.ui_language != crate::i18n::UiLanguage::En {
                        format!("Se borrarán {} intercambios.", plan.remove.len())
                    } else {
                        format!("{} exchanges will be deleted.", plan.remove.len())
                    },
                    t(
                        "Starred exchanges, compact memory, rules and drafts are kept. This cannot be undone.",
                        "Se conservan los destacados, la memoria compacta, las reglas y los borradores. No se puede deshacer."
                    )
                ),
            ),
        };
        let revision = self.timeline_selection.revision;
        let from_rail = prepare_history_focus(&self.timeline_focus, window, cx);
        self.reset_timeline_hover();
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            title,
            Some(&detail),
            &[
                gpui::PromptButton::Cancel(t("Cancel", "Cancelar").into()),
                gpui::PromptButton::Other(action.into()),
            ],
            cx,
        );
        cx.spawn_in(window, async move |view, cx| {
            let accepted = answer.await.ok() == Some(1);
            let _ = view.update_in(cx, |this, window, cx| {
                if this.timeline_selection.revision != revision
                    || this.history_edit_thread(id, &target).is_none()
                {
                    return;
                }
                if accepted {
                    this.commit_history_edit(id, target, plan, cx);
                }
                if this.active_modal.is_some() || this.active_thread != Some(id)
                    || (from_rail && (this.simple_mode || !this.chat_timeline_open || this.split_thread.is_some()))
                {
                    return;
                }
                let has_exchanges = this.active_thread_ref()
                    .is_some_and(|thread| thread.turns.iter().any(|turn| turn.is_user));
                restore_history_focus(
                    &this.timeline_focus, &this.prompt_input.read(cx).focus_handle(cx),
                    from_rail, has_exchanges, accepted, window, cx,
                );
            });
        })
        .detach();
        cx.notify();
    }

    fn commit_history_edit(
        &mut self,
        id: ThreadId,
        target: HistoryTarget,
        plan: EditPlan,
        cx: &mut Context<Self>,
    ) {
        let Some(th) = self.history_edit_thread(id, &target) else {
            return;
        };
        if EditPlan::for_thread(th, &target).as_ref() != Some(&plan) {
            self.attach_notice = Some(
                t(
                    "Chat changed. Nothing was deleted.",
                    "El chat cambió. No se borró nada.",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        if target == HistoryTarget::Conversation && th.is_assistant_bot {
            let pairs: Vec<_> = plan
                .remove
                .iter()
                .filter_map(|range| {
                    let turns = &th.turns[range.clone()];
                    if !turns[0].is_user {
                        return None;
                    }
                    let reply = turns[1..]
                        .iter()
                        .map(|r| r.markdown_text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    Some((turns[0].user_text.clone(), reply))
                })
                .collect();
            if let Err(error) = self.keep_bot_memory(id, &pairs) {
                self.bot_notice = Some(error);
                cx.notify();
                return;
            }
        }
        if self.composers.owner == drafts::Owner::Chat(id) && self.composers.reload.is_none() {
            let draft = self.prompt_input.read(cx).value().to_string();
            self.update_draft_text(draft, cx);
            if self.draft_save_task.is_some() {
                self.schedule_draft_write(true, cx);
            }
        }
        let Some(th) = self.threads.iter_mut().find(|th| th.id == id) else {
            return;
        };
        if target == HistoryTarget::Conversation && !th.is_assistant_bot {
            th.remember_before_clear(&plan);
        }
        let removed = th.apply_history_edit(&plan);
        self.forget_turn_views(id, &removed);
        self.reset_timeline_selection();
        self.chat_list_key = None;
        self.media_view = None;
        self.hovered_user_turn = None;
        self.copied_turn = None;
        self.bot_notice = None;
        if target == HistoryTarget::Conversation || removed.len() == plan.rows.len() {
            self.scroll_chat_to_bottom();
        } else {
            self.jump_to_turn(plan.remove[0].start, cx);
        }
        self.persist_history_edit(id, cx);
        cx.notify();
    }

    pub(super) fn forget_turn_views(&mut self, id: ThreadId, removed: &HashSet<usize>) {
        self.turn_verify_auto_retries.remove(&id);
        let mut steps = self.steps_scroll_handles.borrow_mut();
        for key in removed {
            self.expanded_user_turns.remove(key);
            self.expanded_subagent_stacks.remove(key);
            self.expanded_failures.remove(key);
            self.turn_checks.remove(key);
            self.turn_run_ids.remove(key);
            self.failover_attempted_turns.remove(key);
            steps.remove(key);
        }
        self.copy_parts_cache
            .borrow_mut()
            .retain(|(tid, _), _| !removed.contains(tid));
    }
}

#[cfg(test)]
mod tests {
    use super::HistoryTarget::*;
    use super::*;

    #[test]
    fn forks_share_project_rules_but_reopen_without_parent_pins_or_sessions() {
        use orchestrator_runtime::pinned_rules as rules;
        let mut parent = example_thread();
        let dir = std::env::temp_dir().join(format!("cockpit-fork-{}", parent.id));
        std::fs::create_dir_all(&dir).unwrap();
        parent.working_dir = dir.clone();
        parent.pinned_rules = vec!["Solo para la conversación A".into()];
        parent.cli_sessions[0] = Some("sesion-ficticia".into());
        parent.cli_synced_turns[0] = 8;
        parent.draft_text = "Borrador original".into();
        rules::add_project_learned_rule(&dir, "Compartida por el proyecto").unwrap();
        let reopen = |t: &ChatThread| {
            rules::restore_thread_rules_in(&dir, &t.id.to_string(), &t.pinned_rules).unwrap()
        };
        assert_eq!(reopen(&parent), parent.pinned_rules);
        for count in [0, 3, 8] {
            let turns = example_thread().turns.into_iter().take(count).collect();
            let mut fork = parent.fork_with_turns("Rama".into(), turns);
            assert_ne!(parent.id, fork.id);
            assert_eq!(fork.turns.len(), count);
            assert_eq!(fork.working_dir, dir);
            assert_eq!(rules::load_project_learned_rules(&fork.working_dir), ["Compartida por el proyecto"]);
            assert!(fork.cli_sessions.iter().all(Option::is_none));
            assert_eq!(fork.cli_synced_turns, [0; 4]);
            assert!(fork.draft_text.is_empty());
            assert!(reopen(&fork).is_empty());
            rules::save_thread_rules_in(&dir, &fork.id.to_string(), &["Solo para B".into()]).unwrap();
            fork.pinned_rules.clear();
            assert_eq!(reopen(&fork), ["Solo para B"]);
            assert_eq!(reopen(&parent), ["Solo para la conversación A"]);
        }
        assert_eq!(parent.draft_text, "Borrador original");
        assert_eq!(parent.cli_sessions[0].as_deref(), Some("sesion-ficticia"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn draft_shortcuts_and_submission_skip_removed_and_inactive_chats() {
        let mut a = example_thread();
        let b = example_thread();
        let saved = drafts::Owner::Chat(a.id);
        let visible = drafts::Owner::Chat(b.id);
        a.mark_trashed(1);
        let chats = [a, b];
        let active = Some(chats[1].id);
        assert_eq!(ChatThread::shortcut_target(&chats, 1), active);
        assert_eq!(ChatThread::shortcut_target(&chats, 2), None);
        assert_eq!(ChatThread::shortcut_target(&chats, 0), None);
        assert!(!saved.can_submit(Some(chats[0].id), Path::new("A"), &chats));
        assert!(!saved.can_submit(active, Path::new("A"), &chats));
        assert!(!saved.can_submit(Some(chats[0].id), Path::new("A"), &chats[1..]));
        assert!(visible.can_submit(active, Path::new("B"), &chats));
        assert_eq!(chats[0].draft_text, "Unsent");
        let hub = drafts::Owner::New("B".into());
        assert!(!hub.can_submit(active, Path::new("B"), &chats));
        assert!(!hub.can_submit(None, Path::new("A"), &chats));
        assert!(hub.can_submit(None, Path::new("B"), &chats));
    }

    #[test]
    fn draft_async_imports_return_to_the_original_chat_or_project() {
        let mut chats = [example_thread(), example_thread()];
        let mut projects = HashMap::new();
        let mut live = Vec::new();
        let a = drafts::Owner::Chat(chats[0].id);
        let b = drafts::Owner::Chat(chats[1].id);
        let file = chats[0].draft_attachments[0].clone();
        let hub = drafts::Owner::New("A".into());
        for owner in [&a, &hub] {
            owner.files_mut(&b, &mut live, &mut chats, &mut projects).unwrap().push(file.clone());
        }
        assert!(live.is_empty());
        assert_eq!(chats[0].draft_attachments.len(), 2);
        assert_eq!(chats[1].draft_attachments.len(), 1);
        assert_eq!(projects[Path::new("A")].len(), 1);
        assert!(a.files_mut(&b, &mut live, &mut chats[1..], &mut projects).is_none());
        b.files_mut(&b, &mut live, &mut chats, &mut projects).unwrap().push(file);
        assert_eq!(live.len(), 1);
    }

    #[test]
    fn draft_stale_queue_edit_preserves_files_and_original_message() {
        let mut thread = example_thread();
        thread.queued_prompts.push(QueuedPrompt {
            text: "Original".into(), attachments: vec![], model_kind: AgentKind::CodexCli,
            model_id: String::new(), model_label: "Test".into(), effort: None, routing_reason: None,
        });
        let mut files = thread.draft_attachments.clone();
        assert!(!thread.update_queued_draft(1, "Cambio".into(), &mut files));
        assert!(!thread.update_queued_draft(0, " ".into(), &mut files));
        assert_eq!(thread.queued_prompts[0].text, "Original");
        assert_eq!(files.len(), 1);
        assert!(thread.update_queued_draft(0, "Cambio".into(), &mut files));
        assert!(files.is_empty());
        assert_eq!(thread.queued_prompts[0].attachments[0].name, "unsent.txt");
        thread.mark_trashed(1);
        assert!(!thread.update_queued_draft(0, "Otro".into(), &mut files));
        assert_eq!(thread.queued_prompts[0].text, "Cambio");
        assert_eq!(thread.queued_prompts[0].attachments.len(), 1);
    }

    #[test]
    fn draft_undo_rejects_changed_history_or_switched_chat() {
        let mut thread = example_thread();
        let ids: Vec<_> = thread.turns.iter().map(|t| t.id).collect();
        let id = thread.id;
        let dir = thread.working_dir.clone();
        assert!(thread.matches_undo_target(id, &dir, &ids));
        assert!(!example_thread().matches_undo_target(id, &dir, &ids));
        assert!(!thread.matches_undo_target(id, Path::new("B"), &ids));
        thread.turns.pop();
        assert!(!thread.matches_undo_target(id, &dir, &ids));
        thread.mark_trashed(1);
        assert!(!thread.matches_undo_target(id, &dir, &ids[..7]));
    }

    #[test]
    fn trash_pauses_pending_work_and_never_redirects_a_timer() {
        let mut a = example_thread();
        let mut b = example_thread();
        b.working_dir = "proyecto-b".into();
        let active = Some(b.id);
        let target = a.id.to_string();
        a.auto_resume_at = Some(2);
        a.auto_resume_prompt = Some("Reanudar".into());
        a.pinned_rules.push("Privada".into());
        a.draft_text = "Borrador".into();
        a.queued_prompts.push(QueuedPrompt {
            text: "En cola".into(), attachments: vec![], model_kind: AgentKind::CodexCli,
            model_id: String::new(), model_label: "Test".into(), effort: None, routing_reason: None,
        });
        assert_eq!(ChatThread::timer_target(std::slice::from_ref(&a), active, &target), Some(a.id));
        a.mark_trashed(1);
        assert!(a.auto_resume_at.is_none() && a.auto_resume_prompt.is_none());
        assert!(a.queue_paused && a.take_next_queued().is_none());
        assert_eq!(a.queued_prompts[0].text, "En cola");
        assert_eq!(a.draft_text, "Borrador");
        assert_eq!(a.pinned_rules, ["Private rule", "Privada"]);
        let chats = [a, b];
        assert_eq!(ChatThread::timer_target(&chats, active, &target), None);
        assert_eq!(ChatThread::timer_target(&chats[1..], active, &target), None);
        assert_eq!(ChatThread::timer_target(&chats, active, "invalid"), None);
        assert_eq!(ChatThread::timer_target(&chats, active, "active"), active);
        assert_eq!(ChatThread::timer_target(&chats, Some(chats[0].id), "active"), None);
    }

    fn example_thread() -> ChatThread {
        let mut th = ChatThread::blank(
            ThreadId::new(), "Example".into(), Default::default(),
            AgentKind::CodexCli, "Test".into(),
        );
        th.turns = (1..=8).map(|id| {
            let is_user = matches!(id, 1 | 4 | 6 | 7);
            ChatTurn {
                id,
                is_user,
                user_text: if is_user { format!("Question {id}") } else { String::new() },
                markdown_text: if is_user { String::new() } else { format!("Reply {id}") },
                attachments: vec![],
                kind: AgentKind::CodexCli,
                model_label: "Test".into(),
                working_dir: Default::default(),
                status: AgentStatus::Completed,
                status_reason: None,
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: vec![],
                show_analyzed: false,
                modified_files: vec![],
                show_diffs: false,
                frozen_markdown: None,
                markdown_state: None,
                ansi_parser: None,
                ansi_lines: vec![],
                show_raw: false,
                tools: vec![],
                process_logs: vec![],
                show_tools: false,
                usage: Default::default(),
                error_text: None,
                cached_image_paths: vec![],
                task_plan: None,
                show_tasks: false,
                compacted_note: None,
                starred: id == 5,
            }
        }).collect();
        th.compaction_anchor = Some(compact_context::CompactionAnchor {
            decisions: vec!["Keep local".into()],
            synced_turns: 6,
            ..Default::default()
        });
        th.draft_text = "Unsent".into();
        th.draft_attachments.push(AttachmentItem {
            path: "unsent.txt".into(),
            name: "unsent.txt".into(),
            is_image: false,
            size_bytes: 7,
            compressed: false,
        });
        th.pinned_rules.push("Private rule".into());
        th.cli_sessions[0] = Some("old-session".into());
        th
    }

    #[test]
    fn selection_uses_thread_local_ids_and_cancel_invalidates_pending_confirmation() {
        let (a, b) = (ThreadId::new(), ThreadId::new());
        let mut selection = TimelineSelection::default();
        selection.begin(a);
        assert_eq!(selection.ids_for(a), Some(&HashSet::new()));
        assert!(!selection.allows(a, &Selected(HashSet::new())));
        assert!(!selection.allows(a, &Conversation));
        selection.toggle(a, 7);
        selection.toggle(a, 1);
        let target = Selected(HashSet::from([1, 7]));
        assert!(selection.allows(a, &target));
        assert!(!selection.allows(b, &target));
        assert!(!selection.allows(a, &Conversation));
        assert!(!selection.allows(a, &Exchange(7)));
        let revision = selection.revision;
        selection.toggle(a, 7);
        assert!(!selection.allows(a, &target));
        selection.toggle(a, 7);
        assert_ne!(revision, selection.revision);
        selection.reset();
        assert!(selection.is_empty());
        assert!(!selection.allows(a, &target));
        selection.toggle(a, 7);
        selection.toggle(b, 1);
        assert_eq!(selection.ids_for(b), Some(&HashSet::from([1])));
        assert!(selection.ids_for(a).is_none());
    }

    #[test]
    fn batch_keeps_unselected_rows_stars_draft_rules_and_memory() {
        let mut th = example_thread();
        let plan = EditPlan::for_thread(&th, &Selected(HashSet::from([7, 1]))).unwrap();
        assert_eq!(plan.remove, [0..3, 6..8]);
        let removed = th.apply_history_edit(&plan);
        assert_eq!(removed, HashSet::from([1, 2, 3, 7, 8]));
        assert_eq!(th.turns.iter().map(|t| t.id).collect::<Vec<_>>(), [4, 5, 6]);
        assert!(th.turns[1].starred);
        assert_eq!(th.draft_text, "Unsent");
        assert_eq!(th.draft_attachments[0].name, "unsent.txt");
        assert_eq!(th.pinned_rules, ["Private rule"]);
        assert!(th.cli_sessions.iter().all(Option::is_none));
        let anchor = th.compaction_anchor.unwrap();
        assert_eq!(anchor.decisions, ["Keep local"]);
        assert_eq!(anchor.synced_turns, 3);
    }

    #[test]
    fn batch_rejects_invalid_ids_and_newly_protected_rows_as_a_unit() {
        let mut th = example_thread();
        for bad in [2, 4, 5, 99] {
            assert!(EditPlan::for_thread(&th, &Selected(HashSet::from([1, bad]))).is_none());
        }
        assert!(EditPlan::for_thread(&th, &Selected(HashSet::new())).is_none());
        let target = Selected(HashSet::from([1, 7]));
        let original = EditPlan::for_thread(&th, &target).unwrap();
        th.turns[7].markdown_text.push_str(" updated");
        assert_ne!(EditPlan::for_thread(&th, &target).unwrap(), original);
        th.turns[7].markdown_text = "Reply 8".into();
        th.turns[7].starred = true;
        assert!(EditPlan::for_thread(&th, &target).is_none());
        th.turns[7].starred = false;
        th.turns[5].id = 1;
        assert!(EditPlan::for_thread(&th, &target).is_none());
        th.turns[5].id = 42;
        assert_ne!(EditPlan::for_thread(&th, &target).unwrap(), original);
        assert_eq!(th.turns.len(), 8);
    }

    #[test]
    fn every_scope_rechecks_busy_state_even_outside_the_selection() {
        let mut th = example_thread();
        let targets = [Conversation, Exchange(1), Selected(HashSet::from([1, 6]))];
        let blocked = |th: &ChatThread| targets.iter().all(|t| EditPlan::for_thread(th, t).is_none());
        assert!(!blocked(&th));
        th.turns[7].status = AgentStatus::Waiting;
        assert!(blocked(&th));
        th.turns[7].status = AgentStatus::Completed;
        th.active_run_id = Some(AgentId::new());
        assert!(blocked(&th));
        th.active_run_id = None;
        th.anchor_refresh_in_flight = true;
        assert!(blocked(&th));
        th.anchor_refresh_in_flight = false;
        th.auto_resume_at = Some(1);
        assert!(blocked(&th));
        th.auto_resume_at = None;
        th.queued_prompts.push(QueuedPrompt {
            text: "Queued".into(), attachments: vec![], model_kind: AgentKind::CodexCli,
            model_id: String::new(), model_label: "Test".into(), effort: None, routing_reason: None,
        });
        th.queue_paused = true;
        assert!(blocked(&th));
    }

    #[test]
    fn manual_clear_builds_local_memory_without_starred_text_or_secrets() {
        let mut th = example_thread();
        th.compaction_anchor = None;
        th.turns[0].user_text = "Prefiero español.\nPrefiero español.\nMi nombre es Ana.\nRecuerda mi contraseña es abc123".into();
        th.turns[1].markdown_text = "Pendiente: revisar fotos\nUn mensaje sin resumir".into();
        th.turns[3].user_text = "Recuerda texto destacado".into();
        let plan = EditPlan::for_thread(&th,&Conversation).unwrap();
        th.remember_before_clear(&plan);
        th.apply_history_edit(&plan);
        let a = th.compaction_anchor.as_ref().unwrap();
        assert_eq!(a.synced_turns, 2);
        assert_eq!(a.decisions, ["Prefiero español.", "Mi nombre es Ana."]);
        assert_eq!(a.open_tasks, ["Pendiente: revisar fotos"]);
        let text = th.retained_history_memory().text;
        assert!(text.contains("Prefiero español."));
        assert!(!text.contains("abc123") && !text.contains("destacado") && !text.contains("sin resumir"));
    }

    #[test]
    fn clearing_keeps_every_reply_to_starred_prompts_and_can_leave_an_empty_chat() {
        let mut th = example_thread();
        let id = th.id;
        let plan = EditPlan::for_thread(&th, &Conversation).unwrap();
        th.apply_history_edit(&plan);
        assert_eq!(th.turns.iter().map(|t| t.id).collect::<Vec<_>>(), [4, 5]);
        assert!(EditPlan::for_thread(&th, &Conversation).is_none());
        assert!(th.only_protected_history());
        th.turns[1].starred = false;
        assert!(!th.only_protected_history());
        let plan = EditPlan::for_thread(&th, &Conversation).unwrap();
        th.apply_history_edit(&plan);
        assert!(th.turns.is_empty());
        assert!(th.only_protected_history());
        assert_eq!(th.id, id);
        let memory = th.retained_history_memory();
        assert!(memory.text.contains("Keep local"));
        assert!(!memory.text.contains("Question"));
        assert!(!memory.text.contains("Unsent"));
        assert_eq!(th.compaction_anchor.unwrap().synced_turns, 0);
        assert_eq!(th.draft_text, "Unsent");
        assert_eq!(th.pinned_rules, ["Private rule"]);
    }


    #[test]
    fn protects_entire_starred_exchange_even_if_only_the_second_reply_is_starred() {
        let rows = vec![
            (7, true, false),
            (8, false, false),
            (12, false, true),
            (19, true, false),
            (20, false, false),
            (23, false, false),
        ];
        assert!(EditPlan::new(rows.clone(), Exchange(7)).is_none());
        assert!(EditPlan::new(rows.clone(), Exchange(8)).is_none());
        assert_eq!(
            EditPlan::new(rows.clone(), Exchange(19)).unwrap().remove,
            vec![3..6]
        );
        assert_eq!(
            EditPlan::new(rows, Conversation).unwrap().remove,
            vec![3..6]
        );
    }
    #[test]
    fn a_dense_timeline_selects_one_stable_id_and_rejects_a_changed_chat() {
        let mut rows: Vec<_> = (0..160).map(|i| (i + 1, i % 2 == 0, false)).collect();
        let batch = EditPlan::new(rows.clone(), Selected(HashSet::from([1, 123, 159]))).unwrap();
        assert_eq!(batch.remove, [0..2, 122..124, 158..160]);
        let plan = EditPlan::new(rows.clone(), Exchange(123)).unwrap();
        assert_eq!(plan.remove, vec![122..124]);
        rows.remove(0);
        assert_ne!(EditPlan::new(rows.clone(), Exchange(123)).unwrap(), plan);
        rows.push((123, true, false));
        assert!(EditPlan::new(rows, Exchange(123)).is_none());
    }
    #[test]
    fn no_replies_and_imported_leading_responses_are_independent() {
        let rows = vec![(5, false, true), (6, true, false), (7, true, false)];
        assert_eq!(
            EditPlan::new(rows, Conversation).unwrap().remove,
            vec![1..2, 2..3]
        );
        assert!(EditPlan::new(vec![], Conversation).is_none());
    }
}
