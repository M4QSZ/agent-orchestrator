//! Lanzamiento de mensajes rápidos, cola de turnos pendientes e inyección de steer.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn launch_message(
        &mut self,
        trimmed: String,
        interrupt: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_thread.is_some() && !self.can_submit_draft() {
            return;
        }
        let original = self.active_thread.is_none().then(|| self.prompt_input.read(cx).value().to_string());
        let has_imgs = self.attachments.iter().any(|a| a.is_image);
        let (model, eff_override, auto_dec) = self.resolve_model_for_send(&trimmed, has_imgs);
        let auto_reason = auto_dec.map(|d| format!("Auto → {}", d.reason));
        let kind = model.kind;
        let slot = kind_slot(kind);

        self.autocomplete = None;
        self.draft_was_empty = true;
        self.update_draft_text(String::new(), cx);
        self.prompt_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        let staged = std::mem::take(&mut self.attachments);
        self.attach_notice = None;
        if let Some(thread) = self.active_thread_mut() {
            thread.draft_text.clear();
            if thread.should_enqueue_message() {
                let thread_id = thread.id;
                let queue_index = thread.queued_prompts.len();
                thread.queued_prompts.push(QueuedPrompt {
                    text: trimmed,
                    attachments: staged,
                    model_kind: kind,
                    model_id: model.id.clone(),
                    model_label: model.label.to_string(),
                    effort: eff_override,
                    routing_reason: auto_reason,
                });
                self.code_quotes.clear();
                if interrupt {
                    self.send_queued_now(thread_id, queue_index, cx);
                } else {
                    self.promote_thread_to_top(thread_id);
                    self.save_workspace_snapshot();
                    cx.notify();
                }
                return;
            }
            thread.queue_paused = false;
        }
        self.dispatch_turn_with(trimmed, model, kind, slot, staged, eff_override, auto_reason, cx);
        if self.active_thread.is_some() {
            self.code_quotes.clear();
        } else if let Some(text) = original {
            // Saving first-turn rules failed. Restore the plain draft, not the
            // expanded prompt that would duplicate the chips on the next send.
            self.composers.reload = None;
            self.draft_was_empty = text.trim().is_empty();
            self.prompt_input.update(cx, |i, cx| i.set_value(&text, window, cx));
            self.update_draft_text(text, cx);
        }
    }

    pub(in crate::app) fn quick_send(&mut self, prompt: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit_draft() || self.pending_attachments != 0 {
            return;
        }
        let has_imgs = self.attachments.iter().any(|a| a.is_image);
        let (model, eff_override, auto_dec) = self.resolve_model_for_send(prompt, has_imgs);
        let auto_reason = auto_dec.map(|d| format!("Auto → {}", d.reason));
        let kind = model.kind;
        if let Some(thread) = self.active_thread_mut() {
            if thread.should_enqueue_message() {
                let thread_id = thread.id;
                thread.queued_prompts.push(QueuedPrompt {
                    text: prompt.to_string(),
                    attachments: Vec::new(),
                    model_kind: kind,
                    model_id: model.id.clone(),
                    model_label: model.label.to_string(),
                    effort: eff_override,
                    routing_reason: auto_reason,
                });
                self.promote_thread_to_top(thread_id);
                self.save_workspace_snapshot();
                cx.notify();
                return;
            }
            thread.queue_paused = false;
        }
        let staged: Vec<AttachmentItem> = self.attachments.drain(..).collect();
        self.attach_notice = None;
        self.dispatch_turn_with(
            prompt.to_string(),
            model,
            kind,
            kind_slot(kind),
            staged,
            eff_override,
            auto_reason,
            cx,
        );
        self.prompt_input.update(cx, |i, cx| i.focus(window, cx));
    }

    pub(in crate::app) fn send_queued_now(&mut self, thread_id: ThreadId, queue_index: usize, cx: &mut Context<Self>) {
        // Never dispatch a queued message while the user is actively editing it.
        if self.editing_queue_item.is_some_and(|(tid, _)| tid == thread_id) {
            return;
        }
        let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == thread_id) else {
            return;
        };
        if thread.is_trashed() || !thread.prioritize_queued(queue_index) {
            return;
        }
        thread.queue_paused = false;

        if let Some(run_id) = thread.active_run_id {
            thread.interrupting = true;
            self.save_workspace_snapshot();
            self.orchestrator.interrupt_agent(run_id);
            cx.notify();
        } else {
            self.pop_and_run_next_queued(thread_id, cx);
        }
    }

    /// Promotes a pending mid-run `Guiar` chat bubble to send immediately (Claude-style "Enviar de una vez"),
    /// interrupting the active turn and draining the pending steer queue without duplicating the bubble.
    pub(in crate::app) fn send_pending_steer_now(&mut self, thread_id: ThreadId, turn_id: usize, cx: &mut Context<Self>) {
        let tid_str = thread_id.to_string();
        let pending = orchestrator_runtime::coordination::read_peer_messages(&tid_str, false);
        let steers: Vec<_> = pending
            .iter()
            .filter(|m| m.kind.eq_ignore_ascii_case("steer"))
            .cloned()
            .collect();
        if !steers.is_empty() {
            let others: Vec<_> = pending
                .into_iter()
                .filter(|m| !m.kind.eq_ignore_ascii_case("steer"))
                .collect();
            let _ = orchestrator_runtime::coordination::read_peer_messages(&tid_str, true);
            for m in others {
                let _ = orchestrator_runtime::coordination::send_peer_message(
                    &m.from_thread,
                    &m.to_thread,
                    &m.kind,
                    &m.body,
                );
            }
        }

        // A late correction belongs to its original thread even if the user switched chats.
        let steer_model = self.thread_model(thread_id);
        let mut steer_atts = self
            .pending_steer_attachments
            .remove(&thread_id)
            .unwrap_or_default();

        let Some(th) = self.threads.iter_mut().find(|t| t.id == thread_id) else {
            return;
        };
        let mut fallback_text = String::new();
        if let Some(pos) = th.turns.iter().position(|t| t.id == turn_id && t.is_user) {
            let removed = th.turns.remove(pos);
            fallback_text = removed.user_text;
            if steer_atts.is_empty() {
                steer_atts = removed.attachments;
            }
        }
        // Also remove any other unread pending Guiar bubbles if multiple were bundled together.
        if steers.len() > 1 {
            th.turns.retain(|t| {
                !(t.is_user
                    && t.status_reason
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Guiar") && s.contains('⏳')))
            });
        }
        let body = if !steers.is_empty() {
            steers
                .into_iter()
                .map(|m| m.body)
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            fallback_text
        };
        if body.trim().is_empty() && steer_atts.is_empty() {
            return;
        }
        th.queued_prompts.insert(
            0,
            QueuedPrompt {
                text: format!("[Corrección en vivo del usuario]\n{body}"),
                attachments: steer_atts,
                model_kind: steer_model.kind,
                model_id: steer_model.id.to_string(),
                model_label: steer_model.label.to_string(),
                effort: th
                    .model_selection
                    .as_ref()
                    .and_then(|s| saved_effort(s.effort.as_deref())),
                routing_reason: Some("Guiar (enviado de una vez)".into()),
            },
        );
        self.send_queued_now(thread_id, 0, cx);
    }

    pub(in crate::app) fn pop_and_run_next_queued(&mut self, thread_id: ThreadId, cx: &mut Context<Self>) {
        // Hold auto-dispatch while the user is editing a queued item in this thread.
        if self.editing_queue_item.is_some_and(|(tid, _)| tid == thread_id) {
            return;
        }
        let Some(thread) = self.threads.iter_mut().find(|thread| thread.id == thread_id) else {
            return;
        };
        let Some(prompt) = thread.take_next_queued() else {
            self.save_workspace_snapshot();
            return;
        };
        let model = self.available_models().into_iter().find(|model| {
            model.kind == prompt.model_kind
                && if prompt.model_id.is_empty() {
                    model.label == prompt.model_label
                } else {
                    model.id == prompt.model_id
                }
        }).unwrap_or_else(|| unavailable_model(prompt.model_kind, &prompt.model_id, &prompt.model_label));
        let kind = model.kind;
        self.dispatch_turn_in_thread(
            Some(thread_id),
            prompt.text,
            model,
            kind,
            kind_slot(kind),
            prompt.attachments,
            prompt.effort,
            prompt.routing_reason,
            cx,
        );
    }

    pub(in crate::app) fn dispatch_turn_with(
        &mut self,
        user_prompt: String,
        model: ActiveModel,
        kind: AgentKind,
        slot: usize,
        staged_attachments: Vec<AttachmentItem>,
        effort_override: Option<&'static str>,
        status_hint: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let target = self.active_thread;
        let was_empty = target
            .and_then(|tid| self.threads.iter().find(|t| t.id == tid))
            .is_none_or(|t| t.turns.is_empty());
        if was_empty {
            self.composer_dock_anim_seq = self.composer_dock_anim_seq.wrapping_add(1);
            self.composer_dock_anim_at = Some(std::time::Instant::now());
        }
        self.dispatch_turn_in_thread(
            target,
            user_prompt,
            model,
            kind,
            slot,
            staged_attachments,
            effort_override,
            status_hint,
            cx,
        );
    }

    pub(in crate::app) fn promote_thread_to_top(&mut self, thread_id: ThreadId) {
        if let Some(pos) = self.threads.iter().position(|t| t.id == thread_id) {
            if pos > 0 {
                let thread = self.threads.remove(pos);
                self.threads.insert(0, thread);
            }
        }
    }

}
