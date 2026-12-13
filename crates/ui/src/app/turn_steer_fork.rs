//! Segunda opinión, continuación de turnos parciales, steer en vivo y bifurcación.

use super::*;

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

    pub(in crate::app) fn poll_steer_receipts(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut seen_tids: Vec<ThreadId> = Vec::new();
        for th in &mut self.threads {
            let has_pending = th.turns.iter().any(|t| {
                t.tools
                    .iter()
                    .any(|(k, v)| k == STEER_TOOL_KEY && v.starts_with("pending|"))
                    || (t.is_user
                        && t.status_reason
                            .as_deref()
                            .is_some_and(|s| s.starts_with("Guiar") && s.contains('⏳')))
            });
            if !has_pending {
                continue;
            }
            let tid_str = th.id.to_string();
            if let Some(receipt) = orchestrator_runtime::coordination::take_steer_receipt(&tid_str)
            {
                seen_tids.push(th.id);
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
                            "Guiar · ✓✓ Visto por la IA a las {seen_hm} (en vivo · {})",
                            receipt.via
                        ));
                        changed = true;
                    }
                }
            }
        }
        for tid in seen_tids {
            self.pending_steer_attachments.remove(&tid);
        }
        if changed {
            self.save_workspace_snapshot();
            cx.notify();
        }
    }

    pub(in crate::app) fn steer_active_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tid) = self.active_thread else {
            return;
        };
        let draft = self.prompt_input.read(cx).value().trim().to_string();
        if draft.is_empty() && self.attachments.is_empty() {
            return;
        }
        let att_count = self.attachments.len();
        let mut payload = draft.clone();
        if !self.attachments.is_empty() {
            let paths = self
                .attachments
                .iter()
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
        match orchestrator_runtime::coordination::send_peer_message(
            "user",
            &tid.to_string(),
            "steer",
            &payload,
        ) {
            Ok(_) => {
                let taken_atts = std::mem::take(&mut self.attachments);
                let bubble_atts = taken_atts.clone();
                if !taken_atts.is_empty() {
                    self.pending_steer_attachments
                        .entry(tid)
                        .or_default()
                        .extend(taken_atts);
                }
                self.prompt_input.update(cx, |s, cx| s.set_value("", window, cx));
                self.draft_was_empty = true;
                let bubble_txt = if draft.is_empty() && att_count > 0 {
                    format!("{att_count} adj.")
                } else {
                    draft
                };
                self.push_steer_chat_bubble(tid, bubble_txt, bubble_atts, false, cx);
                self.prompt_opt_notice = None;
            }
            Err(e) => {
                self.prompt_opt_notice = Some(crate::i18n::format_text!("Could not send the live correction. {e}", "No se pudo enviar corrección en vivo: {e}"));
            }
        }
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
        let cwd = self.threads[src_idx].working_dir.clone();
        let last_kind = self.threads[src_idx].last_kind;
        let last_model_label = self.threads[src_idx].last_model_label.clone();
        let model_selection = self.threads[src_idx].model_selection.clone();
        let permission_profile = self.threads[src_idx].permission_profile;
        let pinned_rules = self.threads[src_idx].pinned_rules.clone();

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

        let new_tid = ThreadId::new();
        let fork_title = if base_title.ends_with("(fork)") {
            base_title
        } else {
            format!("{base_title} (fork)")
        };
        self.threads.insert(
            0,
            ChatThread {
                id: new_tid,
                title: fork_title,
                working_dir: cwd.clone(),
                turns: forked_turns,
                active_run_id: None,
                active_turn_ix: None,
                interrupting: false,
                last_kind,
                last_model_label,
                model_selection,
                permission_profile,
                // Fresh CLI sessions so next turn runs with clean context handoff from the forked history.
                cli_sessions: [None, None, None, None],
                cli_synced_turns: [0, 0, 0, 0],
                cli_epoch_start: [0, 0, 0, 0],
                cli_epoch_lean: [false; 4],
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
                pinned_rules: pinned_rules.clone(),
                worktree: None,
                needs_attention: None,
                attention_dismissed_turns: None,
                action_plan: None,
                action_plan_collapsed: false,
                marathon: None,
                compaction_anchor: None,
                epoch_base_sha: None,
                anchor_refresh_in_flight: false,
            },
        );
        if !pinned_rules.is_empty() {
            if let Err(e) = orchestrator_runtime::pinned_rules::save_thread_rules(
                &new_tid.to_string(), &pinned_rules,
            ) {
                self.attach_notice = Some(e);
            }
        }
        self.switch_to_thread(new_tid, window, cx);
        self.save_workspace_snapshot();
        self.scroll_chat_to_bottom();
        cx.notify();
    }

}
