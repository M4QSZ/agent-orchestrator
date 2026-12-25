//! Segunda opinión, continuación de turnos parciales, steer en vivo y bifurcación.

use super::*;

fn steer_payload(draft: &str, attachments: &[AttachmentItem]) -> String {
    let mut payload = draft.to_owned();
    if !attachments.is_empty() {
        let paths = attachments.iter()
            .map(|a| format!("`{}`", a.path.display()))
            .collect::<Vec<_>>()
            .join(", ");
        if !payload.is_empty() {
            payload.push_str("\n\n");
        }
        payload.push_str(&format!(
            "[Adjuntos en vivo: {paths}]\nAbre las imágenes/archivos adjuntos con read_file para verlos."
        ));
    }
    payload
}

pub(super) fn pending_steer(turn: &ChatTurn) -> bool {
    turn.is_user && turn.status_reason.as_deref()
        .is_some_and(|s| s.starts_with("Guiar") && s.contains('⏳'))
}

// Both "Send now" and end-of-turn promotion must use the same complete payloads.
pub(super) fn take_steers(thread: &ChatThread) -> Vec<String> {
    use orchestrator_runtime::coordination::{read_peer_messages, send_peer_message};
    let id = thread.id.to_string();
    if !read_peer_messages(&id, false).iter().any(|msg| msg.is_user_steer_for(&id)) {
        return Vec::new();
    }
    let mut bodies = Vec::new();
    for mut msg in read_peer_messages(&id, true) {
        if !msg.is_user_steer_for(&id) {
            let _ = send_peer_message(&msg.from_thread, &msg.to_thread, &msg.kind, &msg.body);
            continue;
        }
        if msg.body.chars().count() == 2_000 {
            for turn in thread.turns.iter().rev().filter(|t| pending_steer(t)) {
                let payload = steer_payload(&turn.user_text, &turn.attachments);
                if msg.restore_steer_body(&id, &payload)
                    || (!turn.attachments.is_empty()
                        && msg.restore_steer_body(&id, &steer_payload("", &turn.attachments)))
                {
                    break;
                }
            }
        }
        bodies.push(msg.body);
    }
    bodies
}

impl AgentCockpitApp {
    pub(in crate::app) fn request_second_opinion(&mut self, turn_id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread_ref() else {
            return;
        };
        let Some(pos) = thread.turns.iter().position(|t| t.id == turn_id) else {
            return;
        };
        let answer_turn = &thread.turns[pos];
        let answer_kind = answer_turn.kind;
        let answer_model = answer_turn.model_label.clone();
        let answer_text = clip_chars(answer_turn.markdown_text.trim(), 3200);
        let question_text = thread.turns[..pos]
            .iter()
            .rev()
            .find(|t| t.is_user)
            .map(|t| clip_chars(t.user_text.trim(), 1200))
            .unwrap_or_default();

        // Pick a cross-provider model (different engine than the original author) so there is zero conformity bias.
        let avail = self.available_models();
        let preferred_kinds: &[AgentKind] = match answer_kind {
            AgentKind::ClaudeCode => &[AgentKind::CodexCli, AgentKind::Antigravity, AgentKind::OpenCode],
            AgentKind::CodexCli => &[AgentKind::ClaudeCode, AgentKind::Antigravity, AgentKind::OpenCode],
            AgentKind::Antigravity => &[AgentKind::ClaudeCode, AgentKind::CodexCli, AgentKind::OpenCode],
            AgentKind::OpenCode => &[AgentKind::Antigravity, AgentKind::CodexCli, AgentKind::ClaudeCode],
        };
        let picked_ix = preferred_kinds.iter().find_map(|k| {
            avail.iter().position(|m| m.kind == *k && !m.id.starts_with("opencode-go/"))
        });

        let review_prompt = format!(
            "[2da opinión independiente · revisando respuesta de {answer_model}]\n\
             Evalúa críticamente si la respuesta abajo tiene errores, riesgos ocultos o una solución más limpia y directa.\n\n\
             Pregunta original:\n{question_text}\n\n\
             Respuesta a revisar:\n{answer_text}"
        );
        self.fork_thread_at_turn(turn_id, window, cx);
        if let Some(ix) = picked_ix {
            self.set_model_selection(Some(ix), false, None);
        }
        self.quick_send(&review_prompt, window, cx);
    }

    pub(in crate::app) fn continue_from_partial_turn(&mut self, turn_id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread_ref() else {
            return;
        };
        let Some(turn) = thread.turns.iter().find(|t| t.id == turn_id) else {
            return;
        };
        let turn_kind = turn.kind;
        let was_interrupted_err = turn
            .error_text
            .as_deref()
            .is_some_and(|e| e.to_ascii_lowercase().contains("interrupted"));
        let has_session = !was_interrupted_err && thread.cli_sessions[kind_slot(turn_kind)].is_some();
        let tail_limit = if has_session { 300 } else { 600 };
        let tail: String = turn
            .markdown_text
            .chars()
            .rev()
            .take(tail_limit)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let files = turn
            .modified_files
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let cwd = thread.working_dir.clone();
        let git_dirty = if !cwd.ancestors().any(|p| p.join(".git").exists()) {
            String::new()
        } else {
            let mut cmd = std::process::Command::new("git");
            cmd.args(["status", "--short"]).current_dir(&cwd);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            cmd.output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .take(10)
                        .collect::<Vec<_>>()
                        .join(" | ")
                })
                .unwrap_or_default()
        };
        if was_interrupted_err
            && let Some(th) = self.active_thread_mut()
        {
            th.cli_sessions[kind_slot(turn_kind)] = None;
        }
        let mut notes = String::new();
        if !files.is_empty() {
            notes.push_str(&format!("\nArchivos ya tocados: {files}"));
        }
        if !git_dirty.is_empty() {
            notes.push_str(&format!("\nGit en disco ($0): {git_dirty}"));
        }
        let resume_prompt = if tail.trim().is_empty() {
            format!("Corte/interrupción previa. Retoma exacto desde donde quedó sin repetir lo ya hecho.{notes}")
        } else {
            format!(
                "Corte/interrupción previa. Retoma exacto desde donde quedó sin repetir ni deshacer lo ya completado.{notes}\nÚltimo fragmento:\n```text\n{tail}\n```"
            )
        };
        self.quick_send(&resume_prompt, window, cx);
    }

    pub(in crate::app) fn push_steer_chat_bubble(
        &mut self,
        tid: ThreadId,
        text: String,
        attachments: Vec<AttachmentItem>,
        is_remote: bool,
        cx: &mut Context<Self>,
    ) {
        let now_hm = chrono::Local::now().format("%H:%M:%S");
        // Always append a real user chat bubble directly to the conversation stream (never buried
        // inside the assistant's collapsed steps/tools list), with hover "Enviar de una vez".
        let uid = self.alloc_turn_id();
        let prefix = if is_remote { "Guiar remoto" } else { "Guiar" };
        if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
            let kind = th.last_kind;
            let model_label = th.last_model_label.clone();
            let working_dir = th.working_dir.clone();
            th.turns.push(ChatTurn {
                id: uid,
                is_user: true,
                user_text: text,
                attachments,
                kind,
                model_label,
                working_dir,
                status: AgentStatus::Completed,
                status_reason: Some(format!(
                    "{prefix} · ⏳ Enviado a las {now_hm} — esperando lectura…"
                )),
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: Vec::new(),
                show_analyzed: false,
                modified_files: Vec::new(),
                show_diffs: false,
                frozen_markdown: None,
                markdown_text: String::new(),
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
                show_tasks: false,
                task_plan: None,
                compacted_note: None,
                starred: false,
            });
            self.save_workspace_snapshot();
            if self.active_thread == Some(tid) {
                self.scroll_chat_to_bottom();
            }
            cx.notify();
        }
    }

    pub(in crate::app) fn pending_steer_thread_ids(&self) -> Vec<ThreadId> {
        self.threads
            .iter()
            .filter(|th| {
                th.turns.iter().any(|t| {
                    t.tools
                        .iter()
                        .any(|(k, v)| k == STEER_TOOL_KEY && v.starts_with("pending|"))
                        || (t.is_user
                            && t.status_reason
                                .as_deref()
                                .is_some_and(|s| s.starts_with("Guiar") && s.contains('⏳')))
                })
            })
            .map(|th| th.id)
            .collect()
    }

    pub(in crate::app) fn apply_steer_receipts(
        &mut self,
        receipts: Vec<(ThreadId, orchestrator_runtime::coordination::SteerReceipt)>,
        cx: &mut Context<Self>,
    ) {
        if receipts.is_empty() {
            return;
        }
        let mut changed = false;
        for (tid, receipt) in receipts {
            self.pending_steer_attachments.remove(&tid);
            let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) else {
                continue;
            };
            let seen_hm = chrono::DateTime::from_timestamp(receipt.seen_at, 0)
                .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
                .unwrap_or_else(|| chrono::Local::now().format("%H:%M:%S").to_string());
            for turn in &mut th.turns {
                for (k, v) in &mut turn.tools {
                    if k == STEER_TOOL_KEY && v.starts_with("pending|") {
                        let (_, _, _, txt) = parse_steer_entry(v);
                        let owned_txt = txt.to_string();
                        *v = format!("seen|{seen_hm}|{}|{owned_txt}", receipt.via);
                        changed = true;
                    }
                }
                if turn.is_user
                    && turn
                        .status_reason
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Guiar") && s.contains('⏳'))
                {
                    turn.status_reason = Some(format!(
                        "Guiar · Visto por la IA a las {seen_hm} (en vivo · {})",
                        receipt.via
                    ));
                    changed = true;
                }
            }
        }
        if changed {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn steer_active_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit_draft() || self.pending_attachments != 0 || self.editing_queue_item().is_some() {
            return;
        }
        let Some(tid) = self.active_thread else {
            return;
        };
        let draft = self.prompt_input.read(cx).value().trim().to_string();
        if draft.is_empty() && self.attachments.is_empty() {
            return;
        }
        let att_count = self.attachments.len();
        let payload = steer_payload(&draft, &self.attachments);
        let taken_atts = std::mem::take(&mut self.attachments);
        self.schedule_draft_write(true, cx);
        let bubble_atts = taken_atts.clone();
        if !taken_atts.is_empty() {
            self.pending_steer_attachments
                .entry(tid)
                .or_default()
                .extend(taken_atts);
        }
        self.prompt_input.update(cx, |s, cx| s.set_value("", window, cx));
        self.clear_composer_ephemeral_overlays();
        self.draft_was_empty = true;
        let bubble_txt = if draft.is_empty() && att_count > 0 {
            format!("{att_count} adj.")
        } else {
            draft
        };
        self.push_steer_chat_bubble(tid, bubble_txt, bubble_atts, false, cx);
        self.prompt_opt_notice = None;
        let tid_str = tid.to_string();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::coordination::send_peer_message(
                        "user",
                        &tid_str,
                        "steer",
                        &payload,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if let Err(e) = res {
                    this.prompt_opt_notice = Some(crate::i18n::format_text!(
                        "Could not send the live correction. {e}",
                        "No se pudo enviar corrección en vivo: {e}"
                    ));
                    cx.notify();
                    return;
                }
                // Race guard: if the active turn finished while `send_peer_message` was writing
                // to disk, immediately promote and dispatch the pending steer so it never stalls
                // unread in `peer_inbox`.
                let finished_pending_turn_id = this
                    .threads
                    .iter()
                    .find(|t| t.id == tid && !t.is_trashed() && t.active_run_id.is_none())
                    .and_then(|t| t.turns.iter().find(|tu| pending_steer(tu)).map(|tu| tu.id));
                if let Some(turn_id) = finished_pending_turn_id {
                    this.send_pending_steer_now(tid, turn_id, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// #26 — Modo Guía: cancelar un mensaje enviado (pendiente de lectura o en cola) para ahorrar tokens
    /// y devolver su texto/adjuntos al compositor si `restore_to_composer` es true.
    pub(in crate::app) fn cancel_pending_steer(
        &mut self,
        turn_id: usize,
        restore_to_composer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use orchestrator_runtime::coordination::{read_peer_messages, send_peer_message};
        let Some(tid) = self.active_thread else {
            return;
        };
        let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) else {
            return;
        };
        let Some(pos) = th
            .turns
            .iter()
            .position(|t| t.id == turn_id && pending_steer(t))
        else {
            return;
        };
        let removed = th.turns.remove(pos);
        let expected_payload = steer_payload(&removed.user_text, &removed.attachments);
        let tid_str = tid.to_string();
        // Drain peer inbox and put back everything except the cancelled steer entry.
        let mut dropped_one = false;
        for msg in read_peer_messages(&tid_str, true) {
            if !dropped_one
                && msg.is_user_steer_for(&tid_str)
                && (msg.body == expected_payload
                    || msg.body.trim() == removed.user_text.trim()
                    || expected_payload.starts_with(msg.body.trim()))
            {
                dropped_one = true;
                continue;
            }
            let _ = send_peer_message(&msg.from_thread, &msg.to_thread, &msg.kind, &msg.body);
        }
        if let Some(pending_atts) = self.pending_steer_attachments.get_mut(&tid) {
            for att in &removed.attachments {
                if let Some(idx) = pending_atts.iter().position(|a| a.path == att.path) {
                    pending_atts.remove(idx);
                }
            }
            if pending_atts.is_empty() {
                self.pending_steer_attachments.remove(&tid);
            }
        }
        if restore_to_composer {
            let current = self.prompt_input.read(cx).value().to_string();
            let restored = if current.trim().is_empty() {
                removed.user_text.clone()
            } else if removed.user_text.trim().is_empty() {
                current
            } else {
                format!("{}\n{}", removed.user_text.trim(), current)
            };
            self.prompt_input.update(cx, |input, cx| {
                input.set_value(restored, window, cx);
                input.focus(window, cx);
            });
            self.draft_was_empty = false;
            for att in removed.attachments {
                if !self.attachments.iter().any(|a| a.path == att.path) {
                    self.attachments.push(att);
                }
            }
            self.schedule_draft_write(true, cx);
        }
        self.prompt_opt_notice = Some(
            crate::i18n::t(
                "Guide message cancelled — zero tokens spent.",
                "Mensaje de Guía cancelado — 0 tokens gastados.",
            )
            .to_string(),
        );
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn fork_thread_at_turn(
        &mut self,
        target_turn_id: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(src_tid) = self.active_thread else {
            return;
        };
        let Some(src_idx) = self.threads.iter().position(|t| t.id == src_tid) else {
            return;
        };
        let Some(cut_ix) = self.threads[src_idx]
            .turns
            .iter()
            .position(|t| t.id == target_turn_id)
        else {
            return;
        };

        let base_title = self.threads[src_idx].title.clone();
        // Snapshot cloned turn payloads before mutating self.alloc_turn_id().
        let snapshots: Vec<(bool, String, String, AgentKind, String, PathBuf, Vec<ModifiedFileEntry>)> =
            self.threads[src_idx].turns[..=cut_ix]
                .iter()
                .map(|t| {
                    (
                        t.is_user,
                        t.user_text.clone(),
                        t.markdown_text.clone(),
                        t.kind,
                        t.model_label.clone(),
                        t.working_dir.clone(),
                        t.modified_files.clone(),
                    )
                })
                .collect();

        let mut forked_turns = Vec::with_capacity(snapshots.len());
        for (is_user, user_text, markdown_text, kind, model_label, working_dir, modified_files) in snapshots {
            let tid = self.alloc_turn_id();
            let frozen = (!markdown_text.is_empty()).then(|| gpui::SharedString::from(markdown_text.clone()));
            forked_turns.push(ChatTurn {
                id: tid,
                is_user,
                user_text,
                attachments: Vec::new(),
                kind,
                model_label,
                working_dir,
                status: AgentStatus::Completed,
                status_reason: None,
                thinking_text: String::new(),
                show_thinking: false,
                analyzed_files: Vec::new(),
                show_analyzed: false,
                modified_files,
                show_diffs: false,
                frozen_markdown: frozen,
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
                show_tasks: false,
                compacted_note: None,
                starred: false,
            });
        }

        let fork_title = if base_title.ends_with("(fork)") {
            base_title
        } else {
            format!("{base_title} (fork)")
        };
        let forked = self.threads[src_idx].fork_with_turns(fork_title, forked_turns);
        let new_tid = forked.id;
        self.threads.insert(0, forked);
        self.switch_to_thread(new_tid, window, cx);
        self.save_workspace_snapshot();
        self.scroll_chat_to_bottom();
        cx.notify();
    }

}
