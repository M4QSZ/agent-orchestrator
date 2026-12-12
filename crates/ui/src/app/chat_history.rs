//! Explicit edits to the visible history. Never use the thread trash path here:
//! it also removes project state, saved rules and the thread identity.
use super::*;
use crate::i18n::t;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryTarget {
    Exchange(usize),
    Conversation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EditPlan {
    // Revalidate the exact order, roles and star state after the prompt. A
    // timeline bucket or a scroll offset is never a deletion identifier.
    rows: Vec<(usize, bool, bool)>,
    remove: Vec<Range<usize>>,
}

impl EditPlan {
    fn new(rows: Vec<(usize, bool, bool)>, target: HistoryTarget) -> Option<Self> {
        let mut remove = Vec::new();
        let mut start = 0;
        for end in 1..=rows.len() {
            if end < rows.len() && !rows[end].1 {
                continue;
            }
            let matches = match target {
                HistoryTarget::Conversation => true,
                HistoryTarget::Exchange(id) => rows[start].1 && rows[start].0 == id,
            };
            if matches && !rows[start..end].iter().any(|row| row.2) {
                remove.push(start..end);
            }
            start = end;
        }
        if let HistoryTarget::Exchange(id) = target
            && rows.iter().filter(|r| r.0 == id).count() != 1
        {
            return None;
        }
        (!remove.is_empty()).then_some(Self { rows, remove })
    }

    fn for_thread(thread: &ChatThread, target: HistoryTarget) -> Option<Self> {
        if thread.history_busy() {
            return None;
        }
        Self::new(
            thread
                .turns
                .iter()
                .map(|v| (v.id, v.is_user, v.starred))
                .collect(),
            target,
        )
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
        self.compaction_anchor = None;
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
    pub(super) fn confirm_history_edit(
        &mut self,
        id: ThreadId,
        target: HistoryTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(th) = self.active_thread_ref().filter(|t| t.id == id) else {
            return;
        };
        let Some(plan) = EditPlan::for_thread(th, target) else {
            self.attach_notice = Some(
                if th.history_busy() {
                    t(
                        "Wait for the chat and its queue to finish.",
                        "Espera a que terminen el chat y su cola.",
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
        let (title, action, detail) = match target {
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
                        "Starred exchanges, memory and your draft are kept. This cannot be undone.",
                        "Se conservan los intercambios destacados, la memoria y el borrador. No se puede deshacer."
                    )
                ),
            ),
        };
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
            if answer.await.ok() != Some(1) {
                return;
            }
            let _ = view.update_in(cx, |this, _, cx| {
                this.commit_history_edit(id, target, plan, cx);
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
        let Some(th) = self.active_thread_ref().filter(|th| th.id == id) else {
            return;
        };
        if EditPlan::for_thread(th, target).as_ref() != Some(&plan) {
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
        let Some(th) = self.threads.iter_mut().find(|th| th.id == id) else {
            return;
        };
        th.draft_text = self.prompt_input.read(cx).value().to_string();
        let removed = th.apply_history_edit(&plan);
        self.forget_turn_views(id, &removed);
        self.reset_timeline_hover();
        self.chat_list_key = None;
        self.media_view = None;
        self.hovered_user_turn = None;
        self.copied_turn = None;
        self.bot_notice = None;
        if target == HistoryTarget::Conversation {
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
    use super::{EditPlan, HistoryTarget::*};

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
