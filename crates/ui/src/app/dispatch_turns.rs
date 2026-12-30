//! Despacho principal de un turno de agente dentro de un hilo activo.
// cockpit-size: Turn dispatch coordinates model routing, session epochs, prompt composition, and runtime env assembly atomically.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn dispatch_turn_in_thread(
        &mut self,
        target_thread: Option<ThreadId>,
        user_prompt: String,
        model: ActiveModel,
        kind: AgentKind,
        slot: usize,
        staged_attachments: Vec<AttachmentItem>,
        effort_override: Option<&'static str>,
        status_hint: Option<String>,
        cx: &mut Context<Self>,
    ) {
        // A late response for a removed chat must not create a new chat in the active project.
        if let Some(id) = target_thread
            && !self.threads.iter().any(|t| t.id == id && !t.is_trashed())
        {
            return;
        }
        orchestrator_runtime::pc_overlay::clear_pc_control_abort();
        let thread_id = if let Some(existing) = target_thread {
            self.promote_thread_to_top(existing);
            existing
        } else {
            let id = ThreadId::new();
            if self.spaces.current().mode.is_simple() && !usable_working_dir(&self.working_dir) {
                self.working_dir = self.space_chat_dir();
            }
            let base_dir = self.working_dir.clone();
            self.ensure_project_open(&base_dir);
            self.reveal_project_in_sidebar(&base_dir);
            let (thread_cwd, thread_wt) = if self.isolate_next_chat_worktree
                && self.spaces.current().mode.is_programming()
            {
                match orchestrator_runtime::worktree::create_worktree(&self.working_dir, &user_prompt) {
                    Ok(wt) => {
                        self.worktree_status_msg = Some(format!("Worktree listo: {}", wt.branch));
                        let path = wt.worktree_path.clone();
                        (path, Some(wt))
                    }
                    Err(e) => {
                        self.worktree_status_msg = Some(format!("Worktree omitido: {e}"));
                        (self.working_dir.clone(), None)
                    }
                }
            } else {
                (self.working_dir.clone(), None)
            };
            let mut thread = ChatThread::blank(
                id, make_chat_title(&user_prompt), thread_cwd, kind, model.label.clone(),
            );
            if thread_wt.is_some() {
                self.spaces.assign(&thread.working_dir, self.spaces.active);
            }
            thread.worktree = thread_wt;
            thread.permission_profile = self.access;
            // Only a new composer owns pending pins. Remote/queued turns with
            // an explicit target must never consume another draft's rules.
            if target_thread.is_none()
                && let Some(rules) = self.composers.pending_rules.get(&self.working_dir).cloned()
            {
                let dir = self.working_dir.clone();
                let stored = orchestrator_runtime::pinned_rules::save_thread_rules(&id.to_string(), &rules)
                    .and_then(|_| self.set_draft_rules(&dir, Vec::new()));
                if let Err(e) = stored {
                    orchestrator_runtime::pinned_rules::remove_thread_rules(&id.to_string());
                    self.attach_notice = Some(e);
                    self.composers.reload = Some(drafts::Owner::New(dir.clone()));
                    self.composers.projects.insert(dir, user_prompt);
                    self.attachments = staged_attachments;
                    self.schedule_draft_write(true, cx);
                    cx.notify();
                    return;
                }
                thread.pinned_rules = rules;
            }
            thread.model_selection = Some(SavedModelSelection {
                kind: model.kind,
                id: model.id.clone(),
                label: model.label.clone(),
                automatic: self.auto_mode && self.coordinator_mode,
                coordinator: self.coordinator_mode,
                effort: self.effort_choice.map(str::to_owned),
                speed_tier: self.current_speed_tier().map(str::to_owned),
            });
            self.threads.insert(0, thread);
            self.active_thread = Some(id);
            id
        };

        let user_turn_id = self.alloc_turn_id();
        let assistant_turn_id = self.alloc_turn_id();

        let Some(t_ix) = self.threads.iter().position(|t| t.id == thread_id) else {
            return;
        };
        // Queued turns, retries and continuations can run while a different tab is visible.
        let pin = self.threads[t_ix].model_selection.as_ref();
        let coordinator = pin.is_some_and(|p| p.coordinator);
        let automatic = pin.is_some_and(routing::auto_enabled);
        let saved = routing::thread_effort(&self.threads[t_ix]);
        let (model, kind, slot, effort_override) = if !automatic && pin.is_some() {
            let selected = self.thread_model(thread_id);
            let selected_kind = selected.kind;
            let effort = if model.kind == selected_kind && model.id == selected.id {
                saved.or(effort_override)
            } else {
                saved
            };
            (selected, selected_kind, kind_slot(selected_kind), effort)
        } else {
            (model, kind, slot, saved.or(effort_override))
        };
        // Check the target again here. Timers, queued turns and shortcuts bypass the composer.
        // When the provider has no variants, its fixed/default level is the only valid choice.
        if is_general_chat_dir(&self.threads[t_ix].working_dir)
            && !usable_working_dir(&self.threads[t_ix].working_dir)
        {
            let _ = std::fs::create_dir_all(&self.threads[t_ix].working_dir);
        }
        if !usable_working_dir(&self.threads[t_ix].working_dir) {
            let thread_space_id = self.spaces.owner(&self.threads[t_ix].working_dir);
            let is_simple_space = self
                .spaces
                .get(thread_space_id)
                .is_some_and(|s| s.mode.is_simple())
                || self.spaces.current().mode.is_simple();
            if is_simple_space {
                let fallback = self.space_chat_dir();
                self.threads[t_ix].working_dir = fallback;
            }
        }
        let effort_override = effort_override.filter(|_| !model.efforts.is_empty());
        let paused_reason = if !usable_working_dir(&self.threads[t_ix].working_dir) {
            Some(unavailable_project(crate::i18n::current()))
        } else if !automatic && effort_override.is_some_and(|e| !model.efforts.iter().any(|v| v == e)) {
            Some(crate::i18n::t(
                "This model does not advertise the chosen effort. Select Auto or a supported level.",
                "Este modelo no ofrece el esfuerzo elegido. Selecciona Auto o un nivel compatible.",
            ))
        } else if !coordinator && !routing::single_model(&model) {
            Some(crate::i18n::t(
                "Choose a specific model with Coordinator off.",
                "Elige un modelo concreto con Coordinador apagado.",
            ))
        } else {
            None
        };
        if let Some(reason) = paused_reason {
            let th = &mut self.threads[t_ix];
            th.needs_attention = Some(reason.into());
            th.auto_resume_at = None;
            th.auto_resume_prompt = None;
            th.queue_paused = true;
            self.composers.edits.prepend(th, QueuedPrompt {
                text: user_prompt, attachments: staged_attachments, model_kind: kind,
                model_id: model.id, model_label: model.label, effort: effort_override,
                routing_reason: status_hint,
            });
            self.remote_profile = None;
            self.save_workspace_snapshot();
            cx.notify();
            return;
        }
        self.threads[t_ix].auto_resume_at = None;
        self.threads[t_ix].auto_resume_prompt = None;
        // Only dedicated assistant/mascot chats (`is_assistant_bot`) inject a bot persona.
        // Normal chats stay clean with 0 persona tokens and never reset sessions on bot edits.
        if self.threads[t_ix].is_assistant_bot {
            self.refresh_bot_profiles();
        }
        let destination = &self.threads[t_ix];
        let is_bot_chat = destination.is_assistant_bot;
        let assistant = is_bot_chat
            .then(|| self.bot_for_thread(destination.id))
            .flatten();
        let (persona, key) = thread_bot_persona_and_key(is_bot_chat, assistant);
        let th = &mut self.threads[t_ix];
        if th.assistant_context != key {
            th.assistant_context = key;
            th.cli_sessions = [None, None, None, None];
            th.compact_pending = !th.turns.is_empty();
        }
        let is_synthetic_prompt =
            orchestrator_runtime::autocomplete_usage::is_synthetic_internal_prompt(&user_prompt)
                || status_hint
                    .as_deref()
                    .is_some_and(|h| {
                        h.starts_with("Desde móvil")
                            || h.starts_with("Desde Android")
                            || h.starts_with("Desde Cockpit remoto")
                            || h.starts_with("Persistent")
                            || h.starts_with("Maratón")
                            || h.starts_with(desktop_pet::chat_manager::PET_REPORT_STATUS_HINT)
                    });
        if !is_synthetic_prompt {
            self.turn_verify_auto_retries.remove(&thread_id);
            let proj_str = self.threads[t_ix].working_dir.to_string_lossy().to_string();
            use orchestrator_runtime::predictive::EntityKind;
            let mut known_repos = Vec::new();
            let mut known_skills = Vec::new();
            let mut known_bridges = Vec::new();
            let mut known_branches = Vec::new();
            for ent in &self.workspace_entity_index.entities {
                match ent.kind {
                    EntityKind::Repo | EntityKind::Project => known_repos.push(ent.id.clone()),
                    EntityKind::Skill => known_skills.push(ent.id.clone()),
                    EntityKind::Bridge => known_bridges.push(ent.id.clone()),
                    EntityKind::Branch => known_branches.push(ent.id.clone()),
                    _ => {}
                }
            }
            self.autocomplete_usage.record_phrase_with_known(
                &user_prompt,
                &proj_str,
                &known_repos,
                &known_skills,
                &known_bridges,
                &known_branches,
            );
            if user_prompt.trim_start().starts_with('/') {
                self.autocomplete_usage.record_slash_phrase(&user_prompt);
            }
            for tok in user_prompt.split_whitespace().take(32) {
                let cleaned = tok.trim_end_matches([',', '.', ';', ':', ')', '!', '?']);
                if let Some(cmd) = cleaned.strip_prefix('/')
                    && !cmd.is_empty()
                    && !cmd.contains('/')
                {
                    self.autocomplete_usage.record_slash(cmd);
                } else if let Some(file) = cleaned.strip_prefix('@')
                    && !file.is_empty()
                    && !file.contains('@')
                {
                    self.autocomplete_usage.record_file(file);
                }
            }
            self.autocomplete_usage.save_async();
        } else if !user_prompt.trim_start().starts_with("[Stop-Gate") {
            self.turn_verify_auto_retries.remove(&thread_id);
        }

        // Preventive CLI session rotation before Antigravity (>1000 steps exit 2) or context rot ("dumb zone").
        let prev_epoch_needed_bridges = !self.threads[t_ix].cli_epoch_lean[slot];
        let prev_epoch_bridges = self.threads[t_ix].cli_epoch_bridges[slot].clone();
        let mut did_preventive_rotate = false;
        {
            let th = &mut self.threads[t_ix];
            if !th.compact_pending && th.cli_sessions[slot].is_some() {
                let epoch_start = th.cli_epoch_start[slot].min(th.turns.len());
                let epoch_slice = &th.turns[epoch_start..];
                let turns_in_epoch = epoch_slice
                    .iter()
                    .filter(|t| !t.is_user && t.kind == kind)
                    .count();
                let steps_in_epoch: usize = epoch_slice
                    .iter()
                    .filter(|t| !t.is_user && t.kind == kind)
                    .map(|t| t.tools.len())
                    .sum();
                // Require 2 consecutive turns over `rot_threshold` (matching `context_rebase`
                // hysteresis) and never rotate mid-error so hot 90%-discounted KV caches stay warm.
                let prev_ai_turns: Vec<&ChatTurn> = epoch_slice
                    .iter()
                    .rev()
                    .filter(|t| !t.is_user && t.kind == kind && (t.usage.input > 0 || t.usage.cache > 0))
                    .take(2)
                    .collect();
                let has_unresolved_err = epoch_slice
                    .iter()
                    .rev()
                    .find(|t| !t.is_user)
                    .is_some_and(|t| t.error_text.is_some() || t.status == AgentStatus::Error);
                let rot_threshold = compact_context::CompactionProfile::for_model(
                    kind,
                    &model.id,
                    &model.label,
                )
                .near_window_threshold(model.context_window);
                let hit_context_rot = !has_unresolved_err
                    && prev_ai_turns.len() >= 2
                    && prev_ai_turns.iter().all(|t| {
                        should_preventive_context_rot_rotate(
                            turn_context_tokens_per_step(t),
                            rot_threshold,
                            turns_in_epoch,
                        )
                    });
                if hit_context_rot
                    || orchestrator_runtime::long_run::should_rotate_session(
                        kind,
                        turns_in_epoch,
                        steps_in_epoch,
                    )
                {
                    th.compact_pending = true;
                    did_preventive_rotate = true;
                    let rotate_reason = if hit_context_rot {
                        "preventive_context_rot_rotate"
                    } else {
                        "preventive_session_rotate"
                    };
                    orchestrator_runtime::telemetry::record_long_run(
                        "rotate",
                        turns_in_epoch as u32,
                        steps_in_epoch as u32,
                        true,
                        rotate_reason,
                    );
                }
            }
        }

        // Expand smart `@diff` / `@errors` / `@last` virtual mentions cleanly into compact context
        // without blocking the UI thread on `git diff --stat`.
        // Skip async `@diff` re-entry for remote turns so one-shot `self.remote_profile` is never lost.
        let is_remote_turn = self.remote_profile.is_some()
            || status_hint.as_deref() == Some("Chat local (agente)")
            || status_hint
                .as_deref()
                .is_some_and(|h| {
                    h.starts_with("Desde móvil")
                        || h.starts_with("Desde Android")
                        || h.starts_with("Desde Cockpit remoto")
                });
        let mut smart_mention_blocks: Vec<String> = Vec::new();
        {
            let has_tok = |needle: &str| {
                user_prompt
                    .split_whitespace()
                    .any(|tok| tok.trim_matches(|c: char| matches!(c, ',' | '.' | ':' | ';' | ')' | '(')) == needle)
            };
            let proj_dir = self.threads[t_ix].working_dir.clone();
            if has_tok("@diff") && !is_remote_turn && !is_general_chat_dir(&proj_dir) {
                let cached = self
                    .cached_git_diff_stat
                    .get(&proj_dir)
                    .filter(|(ts, _)| ts.elapsed() < std::time::Duration::from_secs(20))
                    .map(|(_, s)| s.clone());
                if let Some(stat) = cached {
                    if !stat.is_empty() {
                        smart_mention_blocks.push(format!("[Contexto @diff]\n{}", clip_chars(&stat, 1800)));
                    }
                } else {
                    let dir_bg = proj_dir.clone();
                    cx.spawn(async move |weak, cx| {
                        let stat = cx
                            .background_executor()
                            .spawn(async move {
                                let mut cmd = std::process::Command::new("git");
                                cmd.args(["diff", "--stat"]).current_dir(&dir_bg);
                                #[cfg(windows)]
                                {
                                    use std::os::windows::process::CommandExt;
                                    cmd.creation_flags(0x0800_0000);
                                }
                                cmd.output()
                                    .ok()
                                    .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
                                    .unwrap_or_default()
                            })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.cached_git_diff_stat
                                .insert(proj_dir, (std::time::Instant::now(), stat));
                            this.dispatch_turn_in_thread(
                                Some(thread_id),
                                user_prompt,
                                model,
                                kind,
                                slot,
                                staged_attachments,
                                effort_override,
                                status_hint,
                                cx,
                            );
                        });
                    })
                    .detach();
                    return;
                }
            }
            if has_tok("@errors") {
                if let Some(last_err) = self.threads[t_ix]
                    .turns
                    .iter()
                    .rev()
                    .find_map(|t| t.error_text.as_deref().filter(|s| !s.trim().is_empty()))
                {
                    smart_mention_blocks.push(format!("[Contexto @errors]\n{}", clip_chars(last_err, 1200)));
                }
            }
            if has_tok("@last") {
                if let Some(last_mods) = self.threads[t_ix]
                    .turns
                    .iter()
                    .rev()
                    .find(|t| !t.modified_files.is_empty())
                    .map(|t| {
                        t.modified_files
                            .iter()
                            .take(12)
                            .map(|m| m.path.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                {
                    smart_mention_blocks.push(format!("[Contexto @last · archivos modificados]\n{last_mods}"));
                }
            }

            // Expand smart entity mentions: @repo/@proj/@proyecto, @skill, @branch/@rama,
            // @mcp/@bridge, @chat/@hilo, and @#<symbol> with pure in-memory + bounded file reads.
            const SMART_MENTION_BUDGET: usize = 6000;
            let total_chars = std::cell::Cell::new(
                smart_mention_blocks
                    .iter()
                    .map(|b| b.chars().count())
                    .sum::<usize>(),
            );
            let mut seen_mentions: std::collections::HashSet<String> = std::collections::HashSet::new();
            let strip_ci_prefix = |s: &str, prefix: &str| -> Option<String> {
                if s.len() >= prefix.len()
                    && s.is_char_boundary(prefix.len())
                    && s[..prefix.len()].eq_ignore_ascii_case(prefix)
                {
                    let rest = s[prefix.len()..].trim();
                    if rest.is_empty() {
                        None
                    } else {
                        Some(rest.to_string())
                    }
                } else {
                    None
                }
            };
            let mut push_smart_block = |block: String| {
                let remaining = SMART_MENTION_BUDGET.saturating_sub(total_chars.get());
                if remaining < 40 || block.is_empty() {
                    return;
                }
                let final_block = if block.chars().count() > remaining {
                    clip_chars(&block, remaining)
                } else {
                    block
                };
                total_chars.set(total_chars.get() + final_block.chars().count());
                smart_mention_blocks.push(final_block);
            };
            let is_skipped_dir = |name: &str| {
                matches!(name, ".git" | "target" | "node_modules" | "dist" | "build")
            };

            for raw_tok in user_prompt.split_whitespace().take(48) {
                if total_chars.get() >= SMART_MENTION_BUDGET {
                    break;
                }
                let tok = raw_tok.trim_matches(|c: char| matches!(c, ',' | '.' | ':' | ';' | ')' | '('));
                if !tok.starts_with('@') {
                    continue;
                }

                // 1. @repo:<name> / @proj:<name> / @proyecto:<name>
                if let Some(name) = strip_ci_prefix(tok, "@repo:")
                    .or_else(|| strip_ci_prefix(tok, "@proj:"))
                    .or_else(|| strip_ci_prefix(tok, "@proyecto:"))
                {
                    let key = format!("repo:{}", name.to_ascii_lowercase());
                    if !seen_mentions.insert(key) {
                        continue;
                    }
                    let name_low = name.to_ascii_lowercase();
                    let suffix_needle = format!("/{name_low}");
                    let mut found_dir: Option<PathBuf> = self
                        .open_projects
                        .iter()
                        .find(|p| {
                            let fname_match = p
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| n.eq_ignore_ascii_case(&name));
                            if fname_match {
                                return true;
                            }
                            let norm = p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
                            norm == name_low || norm.ends_with(&suffix_needle)
                        })
                        .cloned();

                    if found_dir.is_none() && proj_dir.is_dir() {
                        if let Ok(rd1) = std::fs::read_dir(&proj_dir) {
                            let mut sub_l1 = Vec::new();
                            for entry in rd1.flatten().take(64) {
                                let p = entry.path();
                                if !p.is_dir() {
                                    continue;
                                }
                                let fname = entry.file_name().to_string_lossy().into_owned();
                                if is_skipped_dir(&fname) {
                                    continue;
                                }
                                if fname.eq_ignore_ascii_case(&name) {
                                    found_dir = Some(p);
                                    break;
                                }
                                sub_l1.push(p);
                            }
                            if found_dir.is_none() {
                                'depth2: for dir1 in sub_l1.into_iter().take(24) {
                                    if let Ok(rd2) = std::fs::read_dir(&dir1) {
                                        for entry in rd2.flatten().take(48) {
                                            let p = entry.path();
                                            if !p.is_dir() {
                                                continue;
                                            }
                                            let fname = entry.file_name().to_string_lossy().into_owned();
                                            if is_skipped_dir(&fname) {
                                                continue;
                                            }
                                            if fname.eq_ignore_ascii_case(&name) {
                                                found_dir = Some(p);
                                                break 'depth2;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if let Some(dir) = found_dir {
                        let mut entries = Vec::new();
                        if let Ok(rd) = std::fs::read_dir(&dir) {
                            for entry in rd.flatten() {
                                let fname = entry.file_name().to_string_lossy().into_owned();
                                if is_skipped_dir(&fname) {
                                    continue;
                                }
                                entries.push(fname);
                                if entries.len() >= 25 {
                                    break;
                                }
                            }
                        }
                        entries.sort();
                        let listing = if entries.is_empty() {
                            "(vacío)".to_string()
                        } else {
                            entries.join(", ")
                        };
                        push_smart_block(format!(
                            "[Contexto @repo:{name}]\nRuta: {}\nContenido: {listing}",
                            dir.display()
                        ));
                    }
                    continue;
                }

                // 2. @skill:<name>
                if let Some(name) = strip_ci_prefix(tok, "@skill:") {
                    let key = format!("skill:{}", name.to_ascii_lowercase());
                    if !seen_mentions.insert(key) {
                        continue;
                    }
                    if let Some(s) = self.skills.iter().find(|s| s.name.eq_ignore_ascii_case(&name)) {
                        push_smart_block(format!(
                            "[Contexto @skill:{}]\nDescripción: {}\nUsa la skill '{}' vía cockpit_use_skill(name:\"{}\").",
                            s.name, s.description, s.name, s.name
                        ));
                    }
                    continue;
                }

                // 3. @branch:<name> / @rama:<name>
                if let Some(name) = strip_ci_prefix(tok, "@branch:")
                    .or_else(|| strip_ci_prefix(tok, "@rama:"))
                {
                    let key = format!("branch:{}", name.to_ascii_lowercase());
                    if !seen_mentions.insert(key) {
                        continue;
                    }
                    let current = if !self.git_publish_branch.is_empty() {
                        format!(" (rama actual: {})", self.git_publish_branch)
                    } else {
                        String::new()
                    };
                    push_smart_block(format!(
                        "[Contexto @branch:{name}]\nRama Git referenciada: {name}{current}"
                    ));
                    continue;
                }

                // 4. @mcp:<id> / @bridge:<id>
                if let Some(id) = strip_ci_prefix(tok, "@mcp:")
                    .or_else(|| strip_ci_prefix(tok, "@bridge:"))
                {
                    let key = format!("mcp:{}", id.to_ascii_lowercase());
                    if !seen_mentions.insert(key) {
                        continue;
                    }
                    if let Some(b) = bridges::CATALOG
                        .iter()
                        .find(|b| b.id.eq_ignore_ascii_case(&id) || b.name.eq_ignore_ascii_case(&id))
                    {
                        let enabled = self.bridge_state.get(b.id).is_some_and(|st| st.enabled);
                        let estado = if enabled { "activo" } else { "inactivo" };
                        push_smart_block(format!(
                            "[Contexto @mcp:{}]\nPuente MCP: {} ({}) · estado: {estado}",
                            b.id, b.name, b.id
                        ));
                    } else if let Some(c) = self
                        .custom_bridges
                        .iter()
                        .find(|c| c.name.eq_ignore_ascii_case(&id) || c.id.eq_ignore_ascii_case(&id))
                    {
                        let estado = if c.enabled { "activo" } else { "inactivo" };
                        push_smart_block(format!(
                            "[Contexto @mcp:{}]\nPuente MCP: {} ({}) · estado: {estado}",
                            c.id, c.name, c.id
                        ));
                    }
                    continue;
                }

                // 5. @chat:<ref> / @hilo:<ref>
                if let Some(r) = strip_ci_prefix(tok, "@chat:")
                    .or_else(|| strip_ci_prefix(tok, "@hilo:"))
                {
                    let key = format!("chat:{}", r.to_ascii_lowercase());
                    if !seen_mentions.insert(key) {
                        continue;
                    }
                    let r_low = r.to_ascii_lowercase();
                    let found = self
                        .threads
                        .iter()
                        .find(|t| {
                            t.id != thread_id
                                && !t.is_trashed()
                                && (t.id.to_string().to_ascii_lowercase().starts_with(&r_low)
                                    || t.title.to_ascii_lowercase().contains(&r_low))
                        });
                    if let Some(t) = found {
                        let mut snippets: Vec<String> = t
                            .turns
                            .iter()
                            .rev()
                            .filter_map(|tu| {
                                let raw = if tu.is_user {
                                    tu.user_text.trim()
                                } else {
                                    tu.markdown_text.trim()
                                };
                                if raw.is_empty() {
                                    None
                                } else {
                                    let who = if tu.is_user { "Usuario" } else { "Asistente" };
                                    Some(format!("{who}: {}", clip_chars(raw, 280)))
                                }
                            })
                            .take(2)
                            .collect();
                        snippets.reverse();
                        if !snippets.is_empty() {
                            push_smart_block(format!(
                                "[Contexto @chat:{}]\n{}",
                                t.title,
                                snippets.join("\n")
                            ));
                        }
                    }
                    continue;
                }

                // 6. @#<symbol>
                if let Some(sym) = strip_ci_prefix(tok, "@#") {
                    let key = format!("sym:{}", sym.to_ascii_lowercase());
                    if !seen_mentions.insert(key) {
                        continue;
                    }
                    let sym_low = sym.to_ascii_lowercase();
                    let mut candidates: Vec<PathBuf> = Vec::new();
                    let mut seen_paths: std::collections::HashSet<PathBuf> =
                        std::collections::HashSet::new();
                    let mut push_cand = |raw: &str| -> bool {
                        if candidates.len() >= 16 {
                            return false;
                        }
                        if raw.trim().is_empty() {
                            return true;
                        }
                        let p = Path::new(raw);
                        let full = if p.is_absolute() {
                            p.to_path_buf()
                        } else {
                            proj_dir.join(p)
                        };
                        if !orchestrator_runtime::code_intel::is_skeleton_supported(&full) {
                            return true;
                        }
                        if seen_paths.insert(full.clone()) && full.is_file() {
                            candidates.push(full);
                        }
                        candidates.len() < 16
                    };
                    for df in &self.diff_files {
                        if !push_cand(&df.path) {
                            break;
                        }
                    }
                    'turns: for tu in self.threads[t_ix].turns.iter().rev() {
                        for mf in &tu.modified_files {
                            if !push_cand(&mf.path) {
                                break 'turns;
                            }
                        }
                        for af in &tu.analyzed_files {
                            if !push_cand(af) {
                                break 'turns;
                            }
                        }
                    }

                    let mut matched_block: Option<String> = None;
                    let mut substring_fallback: Option<(PathBuf, String, usize, usize)> = None;
                    'files: for path in &candidates {
                        if std::fs::metadata(path).is_ok_and(|m| m.len() > 512 * 1024) {
                            continue;
                        }
                        let Ok(source) = std::fs::read_to_string(path) else {
                            continue;
                        };
                        let spans = orchestrator_runtime::code_intel::symbol_ranges_for_file(path, &source);
                        for sp in spans {
                            let is_exact = sp
                                .signature
                                .split(|c: char| !c.is_alphanumeric() && c != '_')
                                .any(|ident| ident.eq_ignore_ascii_case(&sym));
                            if is_exact {
                                let start = sp.start_line.max(1);
                                let end = sp.end_line.min(start.saturating_add(79));
                                let slice = source
                                    .lines()
                                    .skip(start.saturating_sub(1))
                                    .take(end.saturating_sub(start).saturating_add(1))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                let rel = path
                                    .strip_prefix(&proj_dir)
                                    .unwrap_or(path)
                                    .display()
                                    .to_string()
                                    .replace('\\', "/");
                                matched_block = Some(format!(
                                    "[Contexto @#{sym} · {rel}:L{start}-L{end}]\n```\n{slice}\n```"
                                ));
                                break 'files;
                            } else if substring_fallback.is_none()
                                && sp.signature.to_ascii_lowercase().contains(&sym_low)
                            {
                                let start = sp.start_line.max(1);
                                let end = sp.end_line.min(start.saturating_add(79));
                                let slice = source
                                    .lines()
                                    .skip(start.saturating_sub(1))
                                    .take(end.saturating_sub(start).saturating_add(1))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                substring_fallback = Some((path.clone(), slice, start, end));
                            }
                        }
                    }
                    if let Some(block) = matched_block {
                        push_smart_block(block);
                    } else if let Some((path, slice, start, end)) = substring_fallback {
                        let rel = path
                            .strip_prefix(&proj_dir)
                            .unwrap_or(&path)
                            .display()
                            .to_string()
                            .replace('\\', "/");
                        push_smart_block(format!(
                            "[Contexto @#{sym} · {rel}:L{start}-L{end}]\n```\n{slice}\n```"
                        ));
                    }
                }
            }
        }

        let (TurnContext { resume_id: native_resume, mut capsule, rebase }, pending_ctx_io) =
            self.threads[t_ix].prepare_context_nonblocking(
                &model,
                &user_prompt,
                &self.handoff_disabled_sections,
            );
        let compacted_note = if rebase.is_some() && !capsule.text.is_empty() {
            let orig_tok = (capsule.original_bytes as u64).div_ceil(3);
            let comp_tok = capsule.estimated_tokens() as u64;
            if orig_tok > comp_tok.saturating_add(120) {
                Some(format!("{} → ~{} tok", fmt_tokens_short(orig_tok), fmt_tokens_short(comp_tok)))
            } else {
                Some(format!("~{} tok", fmt_tokens_short(comp_tok)))
            }
        } else {
            None
        };
        self.handoff_disabled_sections.clear();
        self.handoff_preview_open = false;
        if native_resume.is_none() {
            let thread = &mut self.threads[t_ix];
            thread.cli_sessions[slot] = None;
            thread.cli_synced_turns[slot] = 0;
            thread.cli_epoch_start[slot] = thread.turns.len();
            self.last_cumulative_usage.remove(&(thread_id, slot));
        }
        self.threads[t_ix].compact_pending = false;

        let attach_paths: Vec<PathBuf> = staged_attachments.iter().map(|a| a.path.clone()).collect();
        let attach_badge = if staged_attachments.is_empty() {
            String::new()
        } else {
            let names: Vec<String> = staged_attachments
                .iter()
                .map(|a| format!("{} ({})", a.name, attachments::fmt_bytes(a.size_bytes)))
                .collect();
            format!("\n\n[Adjuntos: {}]", names.join(", "))
        };
        let shown_user_prompt = format!("{user_prompt}{attach_badge}");

        // Auto-seed thread Action Plan if user pasted a structured markdown checklist (>= 3 items).
        if self.threads[t_ix].action_plan.as_ref().is_none_or(|p| p.is_empty())
            && let Some(parsed) = orchestrator_core::TaskPlan::from_markdown_checklists(&user_prompt)
                .filter(|p| p.leaf_counts().1 >= 3)
        {
            self.threads[t_ix].action_plan = Some(parsed);
            self.threads[t_ix].action_plan_collapsed = false;
        }
        // Silently sync living Action Plan only on fresh/compacted/switched sessions so the AI
        // keeps track of unfinished plans without user-forced reopening; the AI owns plan state.
        let plan_ctx_opt = if native_resume.is_none() {
            self.threads[t_ix]
                .action_plan
                .as_ref()
                .and_then(|p| p.prompt_context_summary(false))
        } else {
            None
        };
        let preset_instr_opt = if native_resume.is_none() {
            thread_preset_instructions(
                is_bot_chat,
                self.active_preset_id.as_deref(),
                self.active_preset_instructions.as_deref(),
            )
        } else {
            None
        };
        let bot_persona_opt = persona.filter(|_| native_resume.is_none());
        // Refresh policy on resume too. Remote and agent-originated work never fans out.
        // Coordinator multi-agent delegation is only active in Code (Programming) spaces.
        let is_code_space = self
            .spaces
            .get(self.spaces.owner(&self.threads[t_ix].working_dir))
            .is_none_or(|s| s.mode.is_programming());
        let coordinating = coordinator && is_code_space && !is_remote_turn;
        let coord_ctx_opt = if coordinating {
            Some(router::coordinator_context())
        } else {
            None
        };
        let cwd = self.threads[t_ix].working_dir.clone();
        if self.threads[t_ix].title == "Nuevo chat" {
            self.threads[t_ix].title = make_chat_title(&user_prompt);
        }

        self.threads[t_ix].turns.push(ChatTurn {
            id: user_turn_id,
            is_user: true,
            user_text: shown_user_prompt,
            attachments: staged_attachments,
            kind,
            model_label: model.label.to_string(),
            working_dir: cwd.clone(),
            status: AgentStatus::Completed,
            status_reason: None,
            thinking_text: String::new(),
            show_thinking: false,
            analyzed_files: Vec::new(),
            show_analyzed: false,
            modified_files: Vec::new(),
            show_diffs: false,
            markdown_text: String::new(),
            frozen_markdown: None,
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
        if !attach_paths.is_empty() {
            self.threads[t_ix].refresh_cached_images();
        }

        // Remote turns always default to SafeReadOnly unless an explicitly trusted peer profile was vetted.
        let remote_override = self.remote_profile.take();
        let from_remote = is_remote_turn;
        let continuing = status_hint.as_deref() == Some(persistence_mode::LABEL);
        let status_hint = if rebase.is_some() {
            Some(match status_hint {
                Some(hint) => format!("{hint} · Contexto compactado"),
                None => "Contexto compactado · mismo chat".into(),
            })
        } else {
            status_hint
        };
        // Fold earlier turn checklists down to 1-line bars when a new turn continues an active plan.
        if self.threads[t_ix].action_plan.as_ref().is_some_and(|p| {
            let (d, tot) = p.leaf_counts();
            tot > 0 && (d < tot || !p.reopened_labels().is_empty())
        }) {
            for earlier in &mut self.threads[t_ix].turns {
                if earlier.task_plan.is_some() {
                    earlier.show_tasks = false;
                }
            }
        }
        let assistant_turn_ix = self.threads[t_ix].turns.len();
        self.threads[t_ix].turns.push(ChatTurn {
            id: assistant_turn_id,
            is_user: false,
            user_text: String::new(),
            attachments: Vec::new(),
            kind,
            model_label: model.label.to_string(),
            working_dir: cwd.clone(),
            status: AgentStatus::Thinking,
            status_reason: status_hint.or_else(|| Some("Iniciando…".into())),
            thinking_text: String::new(),
            show_thinking: false,
            analyzed_files: Vec::new(),
            show_analyzed: false,
            modified_files: Vec::new(),
            show_diffs: false,
            markdown_text: String::new(),
            frozen_markdown: None,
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
            compacted_note,
            starred: false,
        });

        let untrusted_remote = from_remote
            && remote_override.is_none_or(|p| p == PermissionProfile::SafeReadOnly);
        // A queued /plan or /review only narrows this turn, never the saved profile.
        let read_once = [slash_commands::PLAN, slash_commands::REVIEW].iter()
            .any(|prefix| user_prompt.starts_with(*prefix));
        let thread_access = if read_once { PermissionProfile::SafeReadOnly }
            else { self.threads[t_ix].permission_profile };
        let run_id = AgentId::new();
        let space_context = self.local_space_context(
            thread_id,
            run_id,
            from_remote,
            continuing,
            read_once,
            native_resume.is_none(),
        );
        // Adaptive thinking-effort routing: pin resolved effort per CLI session epoch so resumed
        // turns never mutate `--model` / `--effort` mid-session (preventing KV-cache invalidation).
        // Re-evaluate only on fresh turns or after >= 2 consecutive failures.
        let effective_effort: Option<&'static str> =
            if effort_override.is_none() && !model.efforts.is_empty() {
                let recent_failures: u8 = self.threads[t_ix]
                    .turns
                    .iter()
                    .rev()
                    .filter(|t| !t.is_user && t.id != assistant_turn_id)
                    .take_while(|t| matches!(t.status, AgentStatus::Error))
                    .count()
                    .min(u8::MAX as usize) as u8;
                let pinned = if native_resume.is_some() && recent_failures < 2 {
                    self.threads[t_ix].cli_epoch_effort[slot]
                        .filter(|e| model.efforts.iter().any(|m| m == e))
                } else {
                    None
                };
                if let Some(eff) = pinned {
                    Some(eff)
                } else {
                    let budget = router::recommend_dynamic_effort(
                        &user_prompt,
                        !attach_paths.is_empty(),
                        recent_failures,
                    );
                    let chosen = model
                        .efforts
                        .iter()
                        .any(|e| e == budget.effort)
                        .then_some(budget.effort);
                    self.threads[t_ix].cli_epoch_effort[slot] = chosen;
                    chosen
                }
            } else {
                self.threads[t_ix].cli_epoch_effort[slot] = effort_override;
                effort_override
            };
        let (resolved_model, resolved_effort) = resolve_active_model(&model, effective_effort);
        let mut base_env = accounts::env_for(kind, self.account_choice[slot].as_deref());
        base_env.push(("COCKPIT_COORDINATOR".into(), if coordinating { "1" } else { "0" }.into()));
        if coordinating {
            // Unspecified helper routes follow a manual chat, never the visible tab.
            if !automatic
                && let Some(id) = &resolved_model
            {
                let engine = match kind {
                    AgentKind::CodexCli => "codex", AgentKind::ClaudeCode => "claude",
                    AgentKind::Antigravity => "antigravity", AgentKind::OpenCode => "opencode",
                };
                base_env.push(("COCKPIT_PIN_ENGINE".into(), engine.into()));
                base_env.push(("COCKPIT_PIN_MODEL".into(), id.clone()));
                if let Some(effort) = &resolved_effort {
                    base_env.push(("COCKPIT_PIN_EFFORT".into(), effort.clone()));
                }
            }
        }
        if from_remote {
            base_env.push(("COCKPIT_REMOTE_RUN".into(), "1".into()));
        }
        base_env.push(("COCKPIT_THREAD_ID".into(), thread_id.to_string()));
        if is_bot_chat {
            base_env.push(("COCKPIT_IS_ASSISTANT_BOT".into(), "1".into()));
            if desktop_pet::presets::current_presets(cx).chat_manager {
                base_env.push(("COCKPIT_PET_CHAT_MANAGER".into(), "1".into()));
            }
        }
        if desktop_pet::chat_manager::is_managed_child(cx, thread_id) {
            base_env.push(("COCKPIT_MANAGED_BY_BOT".into(), "1".into()));
        }
        base_env.push((
            "COCKPIT_THREAD_EPOCH".into(),
            self.threads[t_ix].cli_epoch_start[slot].to_string(),
        ));
        if let Some(prof) = self.mcp_profile.as_deref().filter(|s| !s.trim().is_empty()) {
            base_env.push(("COCKPIT_MCP_PROFILE".into(), prof.to_string()));
        }
        if !from_remote && self.browser_reader_thread() == Some(thread_id) {
            base_env.push(("COCKPIT_BROWSER_READER".into(), "1".into()));
        }
        if let Some(wt) = self.threads[t_ix].worktree.as_ref()
            && let Some(target_dir) = wt.shared_cargo_target.as_ref()
        {
            base_env.push(("CARGO_TARGET_DIR".into(), target_dir.display().to_string()));
        }
        let permission_profile = if from_remote {
            remote_override.unwrap_or(PermissionProfile::SafeReadOnly)
        } else {
            thread_access
        };
        let browser = self.browser && !from_remote;
        let pc_control = self.pc_control
            && !from_remote
            && permission_profile != PermissionProfile::SafeReadOnly;
        let default_caveman_mode = self.caveman_mode;
        let active_preset_id_bg = self.active_preset_id.clone();

        self.turn_run_ids.insert(assistant_turn_id, run_id.to_string());
        self.prune_expired_subagents_for_thread(thread_id, cx);
        if orchestrator_runtime::long_run::strip_auto_recovery_prefix(&user_prompt)
            == user_prompt.trim()
        {
            self.long_run_retry_counts.remove(&thread_id);
        }
        let now_inst = std::time::Instant::now();
        self.turn_started_at.insert(run_id, now_inst);
        self.last_event_at_by_run.insert(run_id, now_inst);
        self.turn_model_ids
            .insert(run_id, (kind, model.id.clone(), model.label.clone()));
        self.threads[t_ix].active_run_id = Some(run_id);
        self.threads[t_ix].active_turn_ix = Some(assistant_turn_ix);
        desktop_pet::status::clear(cx, thread_id);
        self.threads[t_ix].last_kind = kind;
        self.threads[t_ix].last_model_label = model.label.to_string();
        self.run_to_thread.insert(run_id, (thread_id, assistant_turn_ix));

        self.last_stream_save = std::time::Instant::now();
        self.save_workspace_snapshot();
        if self.active_thread == Some(thread_id) {
            self.scroll_chat_to_bottom();
        }
        cx.notify();

        // Offload all filesystem / SQLite / skill / workspace-scan enrichment off the GPUI main
        // thread so sending a message never stalls the UI (eliminates macOS beachball freezes).
        let is_fresh_turn = native_resume.is_none();
        let thread_id_str = thread_id.to_string();
        let epoch_dedup_scope = format!(
            "{thread_id_str}:{slot}:{}",
            self.threads[t_ix].cli_epoch_start[slot]
        );
        let cached_pinned_rules = self.threads[t_ix].pinned_rules.clone();
        let mut pinned_skills = self.threads[t_ix].pinned_skills.clone();
        let muted_skills = self.threads[t_ix].muted_skills.clone();
        let recent_mod_files: Vec<String> = self.threads[t_ix]
            .turns
            .iter()
            .rev()
            .take(6)
            .flat_map(|tu| tu.modified_files.iter().map(|m| m.path.clone()))
            .take(10)
            .collect();
        let bg_cwd = cwd.clone();
        let bg_cloud_no_mcp = self.cloud_no_mcp;
        cx.spawn(async move |weak, cx| {
            let (
                cli_base,
                requested_bridges,
                ai_activated_bridges,
                resumed_goal_plan,
                activated_skills,
                proj_lean_override,
                proj_allowed_bridges,
                latest_pinned_rules,
            ) = cx
                .background_executor()
                .spawn(async move {
                    let latest_pinned_rules =
                        orchestrator_runtime::pinned_rules::restore_thread_rules_in(
                            &skills::app_data_dir(),
                            &thread_id_str,
                            &cached_pinned_rules,
                        )
                        .ok();
                    let proj_cfg = if is_general_chat_dir(&bg_cwd) {
                        orchestrator_runtime::project_config::ProjectConfig::default()
                    } else {
                        orchestrator_runtime::project_config::load_project_config(&bg_cwd)
                    };
                    let caveman_mode = proj_cfg.caveman_mode.unwrap_or(default_caveman_mode);
                    let proj_lean_override = proj_cfg.lean_mcp;
                    let proj_allowed_bridges = if proj_cfg.enabled_bridges.is_empty() {
                        None
                    } else {
                        Some(proj_cfg.enabled_bridges.clone())
                    };
                    if let Some(pid) = active_preset_id_bg.as_deref()
                        && let Some(preset) = orchestrator_runtime::presets::resolve_preset(pid, Some(&bg_cwd))
                    {
                        for sk in preset.skills {
                            if !pinned_skills.iter().any(|p| p.eq_ignore_ascii_case(&sk)) {
                                pinned_skills.push(sk);
                            }
                        }
                    }
                    pending_ctx_io.enrich_capsule(&mut capsule.text);
                    // If this thread has a `/goal` paused in `AwaitingAnswers`, answering in chat
                    // transitions it to `Executing` and wraps the reply with the Master Plan context.
                    let mut effective_user_prompt = user_prompt.clone();
                    let mut resumed_goal_plan = false;
                    if let Some(mut run_st) =
                        orchestrator_runtime::long_run::load_run(&bg_cwd, &thread_id_str)
                        && run_st.active
                        && run_st.stage == orchestrator_runtime::long_run::LongRunStage::AwaitingAnswers
                    {
                        run_st.stage = orchestrator_runtime::long_run::LongRunStage::Executing;
                        run_st.updated_at_utc = chrono::Utc::now().timestamp();
                        let _ = orchestrator_runtime::long_run::save_run(&bg_cwd, &run_st);
                        let _ = orchestrator_runtime::long_run::save_plan_markdown(&bg_cwd, &run_st);
                        effective_user_prompt =
                            orchestrator_runtime::long_run::build_clarification_answered_prompt(
                                &run_st,
                                &user_prompt,
                            );
                        resumed_goal_plan = true;
                    }
                    let skill_outcome = skills::expand_skills_with_options(
                        &effective_user_prompt,
                        &bg_cwd,
                        skills::SkillExpandOptions {
                            dedup_scope: Some(epoch_dedup_scope.as_str()),
                            pinned_skills: &pinned_skills,
                            muted_skills: &muted_skills,
                        },
                    );
                    let request = skill_outcome.prompt;
                    let activated_skills = skill_outcome.activated;
                    let mut requested_bridges =
                        orchestrator_runtime::agent_runner::requested_optional_bridges_for_turn(
                            &effective_user_prompt,
                            &bg_cwd,
                        );
                    // Preserve dynamic AI MCP activation: any bridge enabled via `cockpit_toggle_bridge`
                    // or `cockpit_add_connection` is automatically merged for the next turn even on lean threads.
                    let ai_activated_bridges =
                        orchestrator_runtime::bridges::take_ai_activated_bridges(&thread_id_str);
                    for b in &ai_activated_bridges {
                        if !requested_bridges.iter().any(|x| x.eq_ignore_ascii_case(b)) {
                            requested_bridges.push(b.clone());
                        }
                    }
                    let mut cli_base = String::new();
                    let push_block = |buf: &mut String, block: &str| {
                        let trimmed = block.trim();
                        if trimmed.is_empty() {
                            return;
                        }
                        if !buf.is_empty() {
                            buf.push_str("\n\n");
                        }
                        buf.push_str(trimmed);
                    };
                    if is_fresh_turn {
                        // KV-cache safe prefix order: STATIC -> SEMI-STATIC -> DYNAMIC.
                        if let Some(preset_instr) = preset_instr_opt {
                            push_block(&mut cli_base, &format!("[Active Preset]\n{preset_instr}"));
                        }
                        if let Some(bot_persona) = bot_persona_opt {
                            push_block(&mut cli_base, &bot_persona);
                        }
                        if let Some(coord_ctx) = coord_ctx_opt {
                            push_block(&mut cli_base, coord_ctx);
                        }
                        if caveman_mode {
                            push_block(
                                &mut cli_base,
                                "[Caveman] Ultra-terse output only: short bullets, zero filler, no recap. Keep code, paths, and errors verbatim.",
                            );
                        } else {
                            push_block(
                                &mut cli_base,
                                "[Concise] Be direct and economical. Lead with the result, avoid repetitive narration or multi-option padding, and keep code, paths, and errors exact.",
                            );
                        }
                        if !space_context.trim().is_empty() {
                            push_block(&mut cli_base, &space_context);
                        }
                        if !bg_cloud_no_mcp
                            && let Some(skills_hint) = skills::skills_tier1_prompt_hint(
                                kind,
                                &bg_cwd,
                                &muted_skills,
                                orchestrator_runtime::mcp_server::is_codemode_active(),
                            )
                        {
                            push_block(&mut cli_base, &skills_hint);
                        }
                        // Dynamic per-turn/session blocks placed strictly AFTER static harness instructions.
                        if !capsule.text.is_empty() {
                            push_block(&mut cli_base, &capsule.text);
                        }
                        if let Some(plan_ctx) = plan_ctx_opt {
                            push_block(&mut cli_base, &plan_ctx);
                        }
                        let shared = if coordinating {
                            orchestrator_runtime::coordination::context_for_workspace(
                                &thread_id_str,
                                &bg_cwd,
                            )
                        } else {
                            String::new()
                        };
                        if !shared.is_empty() {
                            push_block(&mut cli_base, &shared);
                        }
                        let merit_refs: Vec<&str> =
                            recent_mod_files.iter().map(String::as_str).collect();
                        let merit = orchestrator_runtime::cli_filter::merit_handoff_notes(
                            &bg_cwd,
                            &merit_refs,
                        );
                        if !merit.is_empty() {
                            push_block(&mut cli_base, &merit);
                        }
                        let mem_ctx = orchestrator_runtime::memory_db::format_prompt_context(
                            &user_prompt,
                            Some(&bg_cwd),
                            900,
                        );
                        if !mem_ctx.is_empty() {
                            push_block(&mut cli_base, &mem_ctx);
                        }
                        if !smart_mention_blocks.is_empty() {
                            push_block(&mut cli_base, &smart_mention_blocks.join("\n\n"));
                        }
                    } else {
                        // Resumed native session: static persona/coordinator/style already live in Turn 1.
                        if !capsule.text.is_empty() {
                            push_block(&mut cli_base, &capsule.text);
                        }
                        if let Some(plan_ctx) = plan_ctx_opt {
                            push_block(&mut cli_base, &plan_ctx);
                        }
                        if !space_context.trim().is_empty() {
                            push_block(&mut cli_base, &space_context);
                        }
                        if !smart_mention_blocks.is_empty() {
                            push_block(&mut cli_base, &smart_mention_blocks.join("\n\n"));
                        }
                    }
                    if cli_base.is_empty() {
                        cli_base = request;
                    } else {
                        cli_base.push_str("\n[Current request]\n");
                        cli_base.push_str(&request);
                    }
                    (
                        cli_base,
                        requested_bridges,
                        ai_activated_bridges,
                        resumed_goal_plan,
                        activated_skills,
                        proj_lean_override,
                        proj_allowed_bridges,
                        latest_pinned_rules,
                    )
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                let Some(t_ix) = this.threads.iter().position(|t| t.id == thread_id) else {
                    return;
                };
                if let Some(latest_rules) = latest_pinned_rules {
                    this.threads[t_ix].pinned_rules = latest_rules;
                }
                if this.threads[t_ix].active_run_id != Some(run_id) || this.threads[t_ix].interrupting
                {
                    return;
                }
                let skills_changed = this.threads[t_ix].last_active_skills != activated_skills;
                this.threads[t_ix].last_active_skills = activated_skills;
                if skills_changed && this.active_thread == Some(thread_id) {
                    cx.notify();
                }
                if resumed_goal_plan {
                    this.threads[t_ix].needs_attention = None;
                    if let Some(tu) = this.threads[t_ix].turns.last_mut()
                        && !tu.is_user
                    {
                        tu.status_reason = Some("Trabajo largo · ejecutando Parte 1".into());
                    }
                    cx.notify();
                }
                let effective_lean_setting = proj_lean_override.unwrap_or(this.lean_mcp);
                let has_proj_bridges = proj_allowed_bridges.is_some();
                let merge_bridges = |dst: &mut Vec<String>, src: &[String]| {
                    for b in src {
                        if !dst.iter().any(|x| x.eq_ignore_ascii_case(b)) {
                            dst.push(b.clone());
                        }
                    }
                };
                let has_ai_activated = !untrusted_remote && !ai_activated_bridges.is_empty();
                let epoch_lean = if is_fresh_turn {
                    let preserve_bridges = did_preventive_rotate
                        && prev_epoch_needed_bridges
                        && !prev_epoch_bridges.is_empty();
                    let mut next_bridges = if preserve_bridges {
                        prev_epoch_bridges
                    } else {
                        Vec::new()
                    };
                    if effective_lean_setting {
                        if !untrusted_remote {
                            merge_bridges(&mut next_bridges, &ai_activated_bridges);
                        }
                    } else {
                        merge_bridges(&mut next_bridges, &requested_bridges);
                    }
                    let lean = untrusted_remote
                        || (effective_lean_setting && !has_ai_activated)
                        || (!effective_lean_setting
                            && next_bridges.is_empty()
                            && !preserve_bridges
                            && !has_proj_bridges);
                    this.threads[t_ix].cli_epoch_lean[slot] = lean;
                    if lean {
                        this.threads[t_ix].cli_epoch_bridges[slot].clear();
                    } else if has_proj_bridges {
                        this.threads[t_ix].cli_epoch_bridges[slot].clear();
                        if !untrusted_remote {
                            merge_bridges(
                                &mut this.threads[t_ix].cli_epoch_bridges[slot],
                                &ai_activated_bridges,
                            );
                        }
                    } else {
                        this.threads[t_ix].cli_epoch_bridges[slot] = next_bridges;
                    }
                    lean
                } else {
                    if !untrusted_remote {
                        if has_ai_activated {
                            merge_bridges(
                                &mut this.threads[t_ix].cli_epoch_bridges[slot],
                                &ai_activated_bridges,
                            );
                            this.threads[t_ix].cli_epoch_lean[slot] = false;
                        }
                        if !effective_lean_setting && !has_proj_bridges {
                            merge_bridges(
                                &mut this.threads[t_ix].cli_epoch_bridges[slot],
                                &requested_bridges,
                            );
                            if !this.threads[t_ix].cli_epoch_bridges[slot].is_empty() {
                                this.threads[t_ix].cli_epoch_lean[slot] = false;
                            }
                        } else if this.threads[t_ix].cli_epoch_lean[slot]
                            && !effective_lean_setting
                            && has_proj_bridges
                        {
                            this.threads[t_ix].cli_epoch_lean[slot] = false;
                        }
                    }
                    untrusted_remote
                        || (effective_lean_setting
                            && this.threads[t_ix].cli_epoch_bridges[slot].is_empty())
                        || this.threads[t_ix].cli_epoch_lean[slot]
                };

                let selective_allowed = if epoch_lean || untrusted_remote {
                    None
                } else if let Some(mut proj) = proj_allowed_bridges.clone() {
                    merge_bridges(&mut proj, &this.threads[t_ix].cli_epoch_bridges[slot]);
                    Some(proj)
                } else if !this.threads[t_ix].cli_epoch_bridges[slot].is_empty() {
                    let mut list =
                        Vec::with_capacity(1 + this.threads[t_ix].cli_epoch_bridges[slot].len());
                    list.push("cockpit".into());
                    list.extend(this.threads[t_ix].cli_epoch_bridges[slot].iter().cloned());
                    Some(list)
                } else {
                    None
                };

                let cloud_no_mcp = this.cloud_no_mcp;
                let mut spec = AgentLaunchSpec {
                    id: run_id,
                    permission_profile,
                    browser: browser && !cloud_no_mcp,
                    pc_control: pc_control && !cloud_no_mcp,
                    lean_mcp: epoch_lean || cloud_no_mcp,
                    cloud_no_mcp,
                    allowed_bridges: if cloud_no_mcp { Some(Vec::new()) } else { selective_allowed },
                    resume_id: native_resume,
                    env: base_env,
                    attachments: attach_paths,
                    skills_expanded: true,
                    ..AgentLaunchSpec::new(kind, cli_base, cwd)
                };
                spec.model = resolved_model;
                spec.effort = resolved_effort;
                spec.speed_tier = this
                    .thread_speed_tier(&this.threads[t_ix])
                    .and_then(|t| routing::saved_speed_tier(kind, Some(t)))
                    .map(str::to_owned);
                this.orchestrator.launch_agent(spec);
            });
        })
        .detach();
    }
}

/// Estimates per-step prompt context tokens for a single assistant turn.
///
/// Multi-tool turns sum token usage across every LLM round-trip in the turn.
/// - For `AgentKind::CodexCli`, OpenAI `input_tokens` already includes cached tokens,
///   so we use `usage.input.max(usage.cache)` instead of `input + cache`.
/// - For other engines, total prompt tokens across the turn are `input + cache`.
/// - Divides by `usage.turns` when multiple step-level usage events were recorded (`>= 2`),
///   otherwise by `(real_tool_count + 1)` matching single-summary multi-tool turns.
pub(in crate::app) fn estimated_turn_context_tokens(
    kind: AgentKind,
    usage: &UsageTotals,
    real_tool_count: usize,
) -> u64 {
    let total_input = if kind == AgentKind::CodexCli {
        usage.input.max(usage.cache)
    } else {
        usage.input.saturating_add(usage.cache)
    };
    if total_input == 0 {
        return 0;
    }
    let steps = if usage.turns >= 2 {
        u64::from(usage.turns)
    } else {
        (real_tool_count as u64).saturating_add(1)
    }
    .max(1);
    total_input / steps
}

pub(in crate::app) fn turn_context_tokens_per_step(turn: &ChatTurn) -> u64 {
    let real_tool_count = turn
        .tools
        .iter()
        .filter(|(k, _)| k != STEER_TOOL_KEY)
        .count();
    estimated_turn_context_tokens(turn.kind, &turn.usage, real_tool_count)
}

pub(in crate::app) fn should_preventive_context_rot_rotate(
    peak_input_tok: u64,
    rot_threshold: u64,
    turns_in_epoch: usize,
) -> bool {
    peak_input_tok >= rot_threshold && turns_in_epoch >= 3
}

fn thread_bot_persona_and_key(
    is_assistant_bot: bool,
    bot: Option<&orchestrator_runtime::assistant_bot::PersonalBotConfig>,
) -> (Option<String>, Option<String>) {
    if !is_assistant_bot {
        return (None, None);
    }
    let Some(bot) = bot else {
        return (None, None);
    };
    let Some(persona) = bot.build_system_block() else {
        return (None, None);
    };
    let key = bot.context_key(&persona);
    (Some(persona), Some(key))
}

fn thread_preset_instructions(
    is_assistant_bot: bool,
    active_preset_id: Option<&str>,
    active_preset_instructions: Option<&str>,
) -> Option<String> {
    if !is_assistant_bot
        && active_preset_id.is_some_and(|id| id.starts_with("pet:"))
    {
        return None;
    }
    active_preset_instructions.map(str::to_owned)
}

#[cfg(test)]
mod bot_isolation_tests {
    use super::{thread_bot_persona_and_key, thread_preset_instructions};
    use orchestrator_runtime::assistant_bot::PersonalBotConfig;

    #[test]
    fn normal_chats_never_receive_mascot_persona_or_context_key() {
        let mut bot = PersonalBotConfig::default();
        bot.name = "Kitsu".into();
        bot.memory_notes.push("private note".into());
        assert_eq!(thread_bot_persona_and_key(false, Some(&bot)), (None, None));
        assert_eq!(thread_bot_persona_and_key(false, None), (None, None));
    }

    #[test]
    fn dedicated_bot_chats_receive_persona_memory_and_key_only_when_enabled() {
        let mut bot = PersonalBotConfig::default();
        bot.name = "Kitsu".into();
        bot.memory_notes.push("private note".into());
        let (persona, key) = thread_bot_persona_and_key(true, Some(&bot));
        let persona = persona.expect("enabled bot chat must include persona");
        assert!(persona.contains("[Personal Assistant Bot · Kitsu]"));
        assert!(persona.contains("private note"));
        assert!(key.is_some());

        bot.enabled = false;
        assert_eq!(thread_bot_persona_and_key(true, Some(&bot)), (None, None));
        assert_eq!(thread_bot_persona_and_key(true, None), (None, None));
    }

    #[test]
    fn pet_quick_presets_only_apply_to_dedicated_bot_chats() {
        let pet_instr = "[Active Companion Presets]\n- Coding mode";
        assert_eq!(
            thread_preset_instructions(false, Some("pet:coding"), Some(pet_instr)),
            None
        );
        assert_eq!(
            thread_preset_instructions(true, Some("pet:coding"), Some(pet_instr)),
            Some(pet_instr.to_string())
        );

        let normal_instr = "Canva template studio rules";
        assert_eq!(
            thread_preset_instructions(false, Some("canva-studio"), Some(normal_instr)),
            Some(normal_instr.to_string())
        );
        assert_eq!(
            thread_preset_instructions(true, Some("canva-studio"), Some(normal_instr)),
            Some(normal_instr.to_string())
        );
    }

    #[test]
    fn multi_step_turn3_and_codex_cache_do_not_falsely_trigger_context_rot() {
        use super::{
            AgentKind, UsageTotals, compact_context, estimated_turn_context_tokens,
            should_preventive_context_rot_rotate,
        };

        // Claude Turn 3 with 8 sequential tool calls (9 LLM steps at ~30k context each):
        // total reported input+cache = 270k, per-step = 30k (< 56k threshold).
        let claude_usage = UsageTotals {
            input: 27_000,
            cache: 243_000,
            turns: 1,
            ..Default::default()
        };
        let claude_per_step =
            estimated_turn_context_tokens(AgentKind::ClaudeCode, &claude_usage, 8);
        assert_eq!(claude_per_step, 30_000);
        let claude_thresh = compact_context::CompactionProfile::for_model(
            AgentKind::ClaudeCode,
            "claude-sonnet-5-5",
            "Sonnet 5.5",
        )
        .near_window_threshold(Some(200_000));
        assert!(!should_preventive_context_rot_rotate(
            claude_per_step,
            claude_thresh,
            3
        ));

        // Codex Turn 3 with 6 tool calls (7 LLM steps at ~40k context each):
        // OpenAI `input` (280k) ALREADY includes `cache` (240k); must NOT double-count to 520k.
        let codex_multi = UsageTotals {
            input: 280_000,
            cache: 240_000,
            turns: 1,
            ..Default::default()
        };
        let codex_per_step =
            estimated_turn_context_tokens(AgentKind::CodexCli, &codex_multi, 6);
        assert_eq!(codex_per_step, 40_000);
        let codex_thresh = compact_context::CompactionProfile::for_model(
            AgentKind::CodexCli,
            "gpt-6.2-sol",
            "Sol",
        )
        .near_window_threshold(Some(200_000));
        assert!(!should_preventive_context_rot_rotate(
            codex_per_step,
            codex_thresh,
            3
        ));

        // Single-step Codex Turn 3 with 50k input (45k cached): 50k < 72k (not 95k).
        let codex_single = UsageTotals {
            input: 50_000,
            cache: 45_000,
            turns: 1,
            ..Default::default()
        };
        let codex_single_tok =
            estimated_turn_context_tokens(AgentKind::CodexCli, &codex_single, 0);
        assert_eq!(codex_single_tok, 50_000);
        assert!(!should_preventive_context_rot_rotate(
            codex_single_tok,
            codex_thresh,
            3
        ));

        // Genuine high-context Codex Turn 3 (80k per step >= 72k) DOES rotate; Turn 2 does not.
        let codex_high = UsageTotals {
            input: 80_000,
            cache: 70_000,
            turns: 1,
            ..Default::default()
        };
        let codex_high_tok =
            estimated_turn_context_tokens(AgentKind::CodexCli, &codex_high, 0);
        assert_eq!(codex_high_tok, 80_000);
        assert!(!should_preventive_context_rot_rotate(
            codex_high_tok,
            codex_thresh,
            2
        ));
        assert!(should_preventive_context_rot_rotate(
            codex_high_tok,
            codex_thresh,
            3
        ));

        // Per-step usage reporting (e.g. AGY/OpenCode with usage.turns >= 2) divides by usage.turns.
        let agy_stepwise = UsageTotals {
            input: 20_000,
            cache: 180_000,
            turns: 5,
            ..Default::default()
        };
        assert_eq!(
            estimated_turn_context_tokens(AgentKind::Antigravity, &agy_stepwise, 8),
            40_000
        );
    }
}
