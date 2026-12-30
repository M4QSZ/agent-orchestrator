//! Integración GUI de `Chat Relay`: hook event-driven de fin de turno, Boot Recovery y banner discreto.

use orchestrator_runtime::chat_relay::engine::{boot_recover_relays_in, on_thread_turn_finished_in};
use orchestrator_runtime::chat_relay::store::{list_relays_in, set_relay_state_in};
use orchestrator_runtime::chat_relay::{RelayAction, RelayLeg, RelayState, RelayTurnOutcome};

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn refresh_active_relays(&mut self, cx: &mut Context<Self>) {
        let base = skills::app_data_dir();
        cx.spawn(async move |weak_self, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { list_relays_in(&base, true).ok() })
                .await;
            let Some(list) = list else {
                return;
            };
            let _ = weak_self.update(cx, |this, cx| {
                let changed = this.active_relays.len() != list.len()
                    || this.active_relays.iter().zip(list.iter()).any(|(a, b)| {
                        a.id != b.id
                            || a.state != b.state
                            || a.round != b.round
                            || a.current_leg != b.current_leg
                            || a.updated_at != b.updated_at
                    });
                if changed {
                    this.active_relays = list;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Boot Recovery al iniciar Cockpit: reanuda relays activos tras cierre o reinicio sin bloquear el hilo UI.
    pub(in crate::app) fn boot_recover_chat_relays(&mut self, cx: &mut Context<Self>) {
        let base = skills::app_data_dir();
        cx.spawn(async move |weak_self, cx| {
            let (actions, list) = cx
                .background_executor()
                .spawn(async move {
                    let actions = boot_recover_relays_in(&base).unwrap_or_default();
                    let list = list_relays_in(&base, true).ok();
                    (actions, list)
                })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                for act in actions {
                    this.execute_relay_action(act, cx);
                }
                if let Some(list) = list {
                    this.active_relays = list;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Hook event-driven llamado al terminar cualquier turno (`Completed` o `Error`) sin bloquear el hilo UI.
    pub(in crate::app) fn on_chat_relay_turn_finished(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        is_error: bool,
        error_text: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some((turn_id, assistant_text, awaiting_approval)) = self
            .threads
            .iter()
            .find(|t| t.id == thread_id)
            .and_then(|th| {
                let turn = th.turns.get(turn_ix)?;
                let th_dir = th.working_dir.to_string_lossy();
                let awaiting = self.pending_approvals.iter().any(|p| {
                    p.decision.is_none() && p.working_dir.eq_ignore_ascii_case(&th_dir)
                });
                Some((turn.id.to_string(), turn.markdown_text.clone(), awaiting))
            })
        else {
            return;
        };

        let outcome = RelayTurnOutcome {
            thread_id: thread_id.to_string(),
            turn_id,
            assistant_text,
            is_error,
            error_text: error_text.map(ToOwned::to_owned),
            awaiting_approval,
        };
        let base = skills::app_data_dir();
        cx.spawn(async move |weak_self, cx| {
            let (action, list) = cx
                .background_executor()
                .spawn(async move {
                    let action = on_thread_turn_finished_in(&base, &outcome).ok();
                    let list = list_relays_in(&base, true).ok();
                    (action, list)
                })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                if let Some(act) = action {
                    this.execute_relay_action(act, cx);
                }
                if let Some(list) = list {
                    let changed = this.active_relays.len() != list.len()
                        || this.active_relays.iter().zip(list.iter()).any(|(a, b)| {
                            a.id != b.id
                                || a.state != b.state
                                || a.round != b.round
                                || a.current_leg != b.current_leg
                                || a.updated_at != b.updated_at
                        });
                    if changed {
                        this.active_relays = list;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn execute_relay_action(
        &mut self,
        action: RelayAction,
        cx: &mut Context<Self>,
    ) {
        match action {
            RelayAction::None => {}
            RelayAction::Dispatch {
                target_thread_id,
                prompt,
                delay_secs,
                round,
                next_leg,
                ..
            } => {
                let Some(tid) = ThreadId::from_uuid_str(&target_thread_id) else {
                    return;
                };
                let label = format!("Chat Relay · Ronda {} ({})", round + 1, next_leg.as_str());
                if delay_secs == 0 {
                    self.dispatch_or_enqueue_relay_prompt(tid, prompt, label, cx);
                } else {
                    cx.spawn(async move |weak_self, cx| {
                        cx.background_executor()
                            .timer(Duration::from_secs(delay_secs))
                            .await;
                        let _ = weak_self.update(cx, |this, cx| {
                            this.dispatch_or_enqueue_relay_prompt(tid, prompt, label, cx);
                            this.refresh_active_relays(cx);
                            cx.notify();
                        });
                    })
                    .detach();
                }
            }
            RelayAction::Notify {
                target_thread_id,
                message,
                ..
            } => {
                if let Some(tid) = ThreadId::from_uuid_str(&target_thread_id) {
                    if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                        th.needs_attention = Some(message);
                    }
                    cx.notify();
                }
            }
        }
    }

    fn dispatch_or_enqueue_relay_prompt(
        &mut self,
        tid: ThreadId,
        prompt: String,
        routing_reason: String,
        cx: &mut Context<Self>,
    ) {
        let Some(is_busy) = self
            .threads
            .iter()
            .find(|t| t.id == tid && !t.is_trashed())
            .map(|t| t.should_enqueue_message())
        else {
            return;
        };
        let model = self.thread_model(tid);
        let effort = self
            .threads
            .iter()
            .find(|t| t.id == tid)
            .and_then(|t| t.model_selection.as_ref())
            .and_then(|s| saved_effort(s.effort.as_deref()));
        if is_busy {
            if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                th.queued_prompts.push(QueuedPrompt {
                    text: prompt,
                    attachments: Vec::new(),
                    model_kind: model.kind,
                    model_id: model.id.to_string(),
                    model_label: model.label.to_string(),
                    effort,
                    routing_reason: Some(routing_reason),
                });
            }
            self.save_workspace_snapshot();
        } else {
            let kind = model.kind;
            self.dispatch_turn_in_thread(
                Some(tid),
                prompt,
                model,
                kind,
                kind_slot(kind),
                Vec::new(),
                effort,
                Some(routing_reason),
                cx,
            );
        }
    }

    /// Indicador discreto de relays activos (`Ronda X/Y · A -> B`) con botones `Pausar`/`Reanudar` y `Detener`.
    pub(in crate::app) fn render_active_relay_banner(
        &self,
        is_dark: bool,
        hairline: gpui::Rgba,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_1()
            .children(self.active_relays.iter().map(|relay| {
                let id_toggle = relay.id.clone();
                let id_stop = relay.id.clone();
                let is_paused = relay.state == RelayState::Paused;
                let arrow = match relay.current_leg {
                    RelayLeg::A => "A → B",
                    RelayLeg::B => "B → A",
                };
                let status_label = if is_paused {
                    format!(
                        "Relay pausado · {} · Ronda {}/{} · {arrow}",
                        relay.name, relay.round, relay.max_rounds
                    )
                } else {
                    format!(
                        "Relay activo · {} · Ronda {}/{} · {arrow}",
                        relay.name,
                        relay.round.saturating_add(1).min(relay.max_rounds),
                        relay.max_rounds
                    )
                };
                let bg = if is_paused {
                    if is_dark { rgba(0xf59e0b16) } else { rgba(0xf59e0b18) }
                } else if is_dark {
                    rgba(0x3b82f618)
                } else {
                    rgba(0x3b82f614)
                };
                h_flex()
                    .w_full()
                    .px_2p5()
                    .py_1()
                    .gap_2()
                    .rounded(crate::theme::radius::control())
                    .bg(bg)
                    .border_1()
                    .border_color(hairline)
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(ui_px(11.))
                            .text_color(cx.theme().foreground)
                            .child(status_label),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(
                                div()
                                    .id(SharedString::from(format!("relay-toggle-{}", relay.id)))
                                    .cursor_pointer()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .border_1()
                                    .border_color(hairline)
                                    .text_size(ui_px(10.5))
                                    .text_color(muted)
                                    .hover(|s| s.text_color(cx.theme().foreground))
                                    .on_click(cx.listener(move |_this, _, _, cx| {
                                        let next = if is_paused {
                                            RelayState::Running
                                        } else {
                                            RelayState::Paused
                                        };
                                        let base = skills::app_data_dir();
                                        let id_bg = id_toggle.clone();
                                        cx.spawn(async move |weak_self, cx| {
                                            cx.background_executor()
                                                .spawn(async move {
                                                    let _ = set_relay_state_in(&base, &id_bg, next, None);
                                                })
                                                .await;
                                            let _ = weak_self.update(cx, |this, cx| {
                                                if next == RelayState::Running {
                                                    this.boot_recover_chat_relays(cx);
                                                } else {
                                                    this.refresh_active_relays(cx);
                                                }
                                            });
                                        })
                                        .detach();
                                    }))
                                    .child(if is_paused { "Reanudar" } else { "Pausar" }),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("relay-stop-{}", relay.id)))
                                    .cursor_pointer()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(crate::theme::radius::control())
                                    .border_1()
                                    .border_color(hairline)
                                    .text_size(ui_px(10.5))
                                    .text_color(gpui::rgb_to_hsla(rgb(0xef4444)))
                                    .on_click(cx.listener(move |_this, _, _, cx| {
                                        let base = skills::app_data_dir();
                                        let id_bg = id_stop.clone();
                                        cx.spawn(async move |weak_self, cx| {
                                            cx.background_executor()
                                                .spawn(async move {
                                                    let _ = set_relay_state_in(
                                                        &base,
                                                        &id_bg,
                                                        RelayState::Stopped,
                                                        None,
                                                    );
                                                })
                                                .await;
                                            let _ = weak_self.update(cx, |this, cx| {
                                                this.refresh_active_relays(cx);
                                            });
                                        })
                                        .detach();
                                    }))
                                    .child("Detener"),
                            ),
                    )
            }))
    }
}
