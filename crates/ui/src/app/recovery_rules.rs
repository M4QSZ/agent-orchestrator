//! Recuperación de chats perdidos, reglas aprendidas (`/learn`) y gestión remota CLI.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn recover_lost_chats(&mut self, args: &str, cx: &mut Context<Self>) {
        let hours = args
            .split_whitespace()
            .next()
            .and_then(|s| s.trim_end_matches('h').parse::<u64>().ok())
            .unwrap_or(96)
            .clamp(1, 720);
        let snap = self.build_workspace_snapshot();
        let existing_threads = snap.threads;
        let known_projects = snap.open_projects;
        let default_dir = self.working_dir.display().to_string();
        self.command_result(
            format!("Buscando chats perdidos en papelera y sesiones CLI (últimas {hours}h)…"),
            cx,
        );
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    workspace_state::recover_cli_threads(
                        &existing_threads,
                        hours,
                        &default_dir,
                        &known_projects,
                    )
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if res.threads.is_empty() {
                    this.command_result(
                        format!(
                            "No se encontraron chats faltantes en las últimas {hours}h (todos ya están cargados en Cockpit). Prueba `/recover 168` para buscar hasta 7 días."
                        ),
                        cx,
                    );
                    return;
                }
                let mut existing_ids: HashSet<String> =
                    this.threads.iter().map(|t| t.id.to_string()).collect();
                let mut existing_cli: HashSet<String> = this
                    .threads
                    .iter()
                    .flat_map(|t| t.cli_sessions.iter().flatten().cloned())
                    .collect();
                let mut imported_lines: Vec<String> = Vec::new();
                for st in res.threads.into_iter().rev() {
                    if existing_ids.contains(&st.id)
                        || st.cli_sessions.iter().flatten().any(|c| existing_cli.contains(c))
                    {
                        continue;
                    }
                    existing_ids.insert(st.id.clone());
                    for c in st.cli_sessions.iter().flatten() {
                        existing_cli.insert(c.clone());
                    }
                    let tid = AgentId::from_uuid_str(&st.id).unwrap_or_else(ThreadId::new);
                    let tdir = if Path::new(&st.working_dir).exists() {
                        PathBuf::from(&st.working_dir)
                    } else {
                        this.working_dir.clone()
                    };
                    if !is_general_chat_dir(&tdir) && !this.open_projects.contains(&tdir) {
                        this.open_projects.push(tdir.clone());
                    }
                    let turn_count = st.turns.len();
                    let mut turns = Vec::with_capacity(turn_count);
                    for tu in st.turns {
                        let uid = this.alloc_turn_id();
                        turns.push(ChatTurn {
                            id: uid,
                            is_user: tu.is_user,
                            user_text: tu.user_text,
                            attachments: tu
                                .attachments
                                .into_iter()
                                .map(AttachmentItem::from)
                                .collect(),
                            kind: tu.kind,
                            model_label: tu.model_label,
                            working_dir: tdir.clone(),
                            status: AgentStatus::Completed,
                            status_reason: None,
                            thinking_text: tu.thinking_text,
                            show_thinking: false,
                            analyzed_files: tu.analyzed_files,
                            show_analyzed: false,
                            modified_files: tu
                                .modified_files
                                .into_iter()
                                .map(|m| ModifiedFileEntry {
                                    path: m.path,
                                    snippet: m.snippet,
                                })
                                .collect(),
                            show_diffs: false,
                            frozen_markdown: (!tu.markdown_text.is_empty())
                                .then(|| gpui::SharedString::from(tu.markdown_text.clone())),
                            markdown_text: tu.markdown_text,
                            markdown_state: None,
                            ansi_parser: None,
                            ansi_lines: Vec::new(),
                            show_raw: false,
                            tools: tu.tools,
                            process_logs: Vec::new(),
                            show_tools: false,
                            usage: UsageTotals {
                                input: tu.usage.input,
                                output: tu.usage.output,
                                cache: tu.usage.cache,
                                thinking: tu.usage.thinking,
                                cost: tu.usage.cost,
                                has_cost: tu.usage.has_cost,
                                turns: tu.usage.turns,
                            },
                            error_text: tu.error_text,
                            cached_image_paths: Vec::new(),
                            show_tasks: tu.task_plan.is_some(),
                            task_plan: tu.task_plan,
                            compacted_note: None,
                            starred: tu.starred,
                        });
                    }
                    let label_title = st.title.clone();
                    let proj_name = tdir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("proyecto")
                        .to_string();
                    let mut restored = ChatThread {
                        id: tid,
                        title: st.title,
                        working_dir: tdir,
                        turns,
                        active_run_id: None,
                        active_turn_ix: None,
                        interrupting: false,
                        last_kind: st.last_kind,
                        last_model_label: st.last_model_label.clone(),
                        model_selection: st.model_selection,
                        permission_profile: st.permission_profile.unwrap_or(PermissionProfile::AcceptEdits),
                        cli_sessions: st.cli_sessions,
                        cli_synced_turns: st.cli_synced_turns,
                        cli_epoch_start: st.cli_epoch_start,
                        cli_epoch_lean: st.cli_epoch_lean,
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
                        usage: UsageTotals {
                            input: st.usage.input,
                            output: st.usage.output,
                            cache: st.usage.cache,
                            thinking: st.usage.thinking,
                            cost: st.usage.cost,
                            has_cost: st.usage.has_cost,
                            turns: st.usage.turns,
                        },
                        quota: None,
                        pinned: false,
                        archived: st.archived,
                        archived_at: st.archived_at,
                        trashed_at: st.trashed_at,
                        is_assistant_bot: st.is_assistant_bot,
                        assistant_context: st.assistant_context.clone(),
                        pinned_rules: st.pinned_rules,
                        pinned_skills: st.pinned_skills,
                        muted_skills: st.muted_skills,
                        last_active_skills: Vec::new(),
                        worktree: None,
                        needs_attention: None,
                        attention_dismissed_turns: None,
                        action_plan: None,
                        action_plan_collapsed: false,
                persistent_mode: None,
                        marathon: None,
                        compaction_anchor: st.compaction_anchor,
                        epoch_base_sha: st.epoch_base_sha,
                        anchor_refresh_in_flight: false,
                        starred_count: 0,
                    };
                    restored.recompute_starred_count();
                    restored.refresh_cached_images();
                    this.threads.insert(0, restored);
                    imported_lines.push(format!(
                        "- [{proj_name}] {label_title} ({turn_count} turnos · {})",
                        st.last_model_label
                    ));
                }
                let snap = this.build_workspace_snapshot();
                workspace_state::save_workspace_state_durable(&snap);
                imported_lines.reverse();
                let header = format!(
                    "Recuperados {} chat(s) (papelera: {}, AGY: {}, Codex: {}, Claude: {}) y guardados con sync durable:\n",
                    imported_lines.len(),
                    res.from_trash,
                    res.from_agy,
                    res.from_codex,
                    res.from_claude
                );
                this.command_result(format!("{header}{}", imported_lines.join("\n")), cx);
            });
        })
        .detach();
    }

    // Project Hub has its own new-chat composer, even when the last thread is still selected.
    pub(super) fn rule_owner(&self) -> drafts::Owner {
        match &self.project_hub_dir {
            Some(dir) => drafts::Owner::New(dir.clone()),
            None => drafts::Owner::at(self.active_thread, &self.working_dir),
        }
    }

    pub(super) fn rule_project_dir(&self) -> PathBuf {
        self.project_hub_dir.clone()
            .or_else(|| self.active_thread_ref().map(|t| t.working_dir.clone()))
            .unwrap_or_else(|| self.working_dir.clone())
    }

    pub(super) fn active_chat_pinned_rules(&self) -> &[String] {
        if self.project_hub_dir.is_none() && let Some(thread) = self.active_thread_ref() {
            return &thread.pinned_rules;
        }
        let dir = self.project_hub_dir.as_ref().unwrap_or(&self.working_dir);
        self.composers.pending_rules.get(dir).map(Vec::as_slice).unwrap_or_default()
    }

    fn active_project_learned_rules(&self) -> Vec<String> {
        let dir = self.rule_project_dir();
        if is_general_chat_dir(&dir) { return Vec::new(); }
        orchestrator_runtime::pinned_rules::load_project_learned_rules(&dir)
    }

    fn change_chat_rules<T>(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Vec<String>) -> Result<T, String>,
    ) -> Result<T, String> {
        use orchestrator_runtime::pinned_rules as pins;
        let owner = self.rule_owner();
        if self.active_modal == Some(ActiveModal::ChatRules)
            && self.pin_editor_owner.as_ref() != Some(&owner)
        {
            return Err(crate::i18n::t("Chat changed. Reopen rules.", "Cambió el chat. Vuelve a abrir las reglas.").into());
        }
        let result = match owner {
            drafts::Owner::Chat(id) => {
                let thread = self.threads.iter_mut().find(|t| t.id == id).ok_or("Chat no disponible.")?;
                let tid = id.to_string();
                let mut rules = pins::restore_thread_rules_in(&skills::app_data_dir(), &tid, &thread.pinned_rules)?;
                if rules != thread.pinned_rules {
                    // A settings call landed before its UI notification. Never remove a stale row.
                    thread.pinned_rules = rules;
                    cx.notify();
                    return Err(crate::i18n::t("Rules changed. Check the updated list.", "Las reglas cambiaron. Revisa la lista actualizada.").into());
                }
                let result = change(&mut rules)?;
                if rules != thread.pinned_rules {
                    pins::save_thread_rules(&tid, &rules)?;
                    thread.pinned_rules = rules;
                    self.save_workspace_snapshot();
                }
                result
            }
            drafts::Owner::New(dir) => {
                let mut rules = self.active_chat_pinned_rules().to_vec();
                let result = change(&mut rules)?;
                if rules != self.active_chat_pinned_rules() {
                    self.set_draft_rules(&dir, rules)?;
                }
                result
            }
        };
        cx.notify();
        Ok(result)
    }

    fn add_pinned_rule(&mut self, rule: &str, cx: &mut Context<Self>) -> Result<bool, String> {
        self.change_chat_rules(cx, |rules| orchestrator_runtime::pinned_rules::append_rule(rules, rule))
    }

    pub(super) fn remove_pinned_rule_at(&mut self, ix: usize, cx: &mut Context<Self>) -> Result<String, String> {
        self.change_chat_rules(cx, |rules| {
            if ix >= rules.len() { return Err("Regla no disponible.".into()); }
            Ok(rules.remove(ix))
        })
    }

    fn clear_pinned_rules(&mut self, cx: &mut Context<Self>) -> Result<usize, String> {
        self.change_chat_rules(cx, |rules| {
            let count = rules.len();
            rules.clear();
            Ok(count)
        })
    }

    pub(super) fn submit_pin_rule_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.pin_rule_input.read(cx).value().to_string();
        let clean = raw.trim();
        if clean.is_empty() { return; }
        let result = match self.active_modal {
            Some(ActiveModal::Projects | ActiveModal::ProjectSettings) => {
                let dir = self.current_modal_project_dir();
                if is_general_chat_dir(&dir) { return; }
                orchestrator_runtime::pinned_rules::add_project_learned_rule(&dir, clean)
            }
            Some(ActiveModal::ChatRules) => self.add_pinned_rule(clean, cx),
            _ => return,
        };
        self.pin_rule_notice = match result {
            Ok(true) => {
                self.pin_rule_input.update(cx, |i, cx| i.set_value("", window, cx));
                None
            }
            Ok(false) => Some(crate::i18n::t("Rule already saved.", "Esta regla ya está guardada.").into()),
            Err(e) => Some(e),
        };
        cx.notify();
    }

    pub(in crate::app) fn handle_pin_command(&mut self, args: &str, cx: &mut Context<Self>) {
        let clean = args.trim();
        let low = clean.to_ascii_lowercase();
        if clean.is_empty() || matches!(low.as_str(), "list" | "listar" | "ver") {
            let chat = self.active_chat_pinned_rules();
            let proj = self.active_project_learned_rules();
            if chat.is_empty() && proj.is_empty() {
                self.command_result(
                    "Sin reglas fijas activas. Usa `/pin <regla>` para este chat, `/learn <regla>` para el proyecto, o abre `Proyectos` en el menú inferior.".into(),
                    cx,
                );
                return;
            }
            let mut lines = Vec::new();
            if !chat.is_empty() {
                lines.push("Reglas fijas de este chat (activas en cada turno y subagentes):".into());
                for (i, r) in chat.iter().enumerate() {
                    lines.push(format!("{}. {r}", i + 1));
                }
            }
            if !proj.is_empty() {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push("Reglas del proyecto (`.cockpit/rules/learned.md`):".into());
                for (i, r) in proj.iter().enumerate() {
                    lines.push(format!("{}. {r}", i + 1));
                }
            }
            lines.push("\nUsa `/unpin <#>` para quitar una regla del chat o `/pin clear` para vaciarlas.".into());
            self.command_result(lines.join("\n"), cx);
            return;
        }
        if matches!(low.as_str(), "clear" | "limpiar" | "all" | "todas") {
            let n = match self.clear_pinned_rules(cx) {
                Ok(n) => n,
                Err(e) => return self.command_result(e, cx),
            };
            self.command_result(
                if n == 0 {
                    "Este chat no tenía reglas fijas.".into()
                } else {
                    format!("Se quitaron {n} regla(s) fija(s) de este chat.")
                },
                cx,
            );
            return;
        }
        match self.add_pinned_rule(clean, cx) {
            Ok(true) => self.command_result(
                format!("Regla fijada para este chat (se inyectará al final de cada turno y en subagentes):\n- {clean}"),
                cx,
            ),
            Ok(false) => self.command_result("Esa regla ya estaba fijada en este chat.".into(), cx),
            Err(e) => self.command_result(e, cx),
        }
    }

    pub(in crate::app) fn handle_unpin_command(&mut self, args: &str, cx: &mut Context<Self>) {
        let sel = args.trim();
        if sel.is_empty() {
            self.command_result(
                "Usa `/unpin <número|texto|all>` para quitar una regla fija de este chat (`/pin` para listar).".into(),
                cx,
            );
            return;
        }
        let low = sel.to_ascii_lowercase();
        if matches!(low.as_str(), "all" | "todas" | "todo" | "clear") {
            let n = match self.clear_pinned_rules(cx) {
                Ok(n) => n,
                Err(e) => return self.command_result(e, cx),
            };
            self.command_result(format!("Se quitaron {n} regla(s) fija(s) de este chat."), cx);
            return;
        }
        let rules = self.active_chat_pinned_rules();
        let target_ix = if let Ok(one_based) = sel.parse::<usize>()
            && one_based >= 1
            && one_based <= rules.len()
        {
            Some(one_based - 1)
        } else {
            rules
                .iter()
                .position(|r| r.eq_ignore_ascii_case(sel))
                .or_else(|| rules.iter().position(|r| r.to_lowercase().contains(&low)))
        };
        if let Some(ix) = target_ix {
            let msg = match self.remove_pinned_rule_at(ix, cx) {
                Ok(removed) => format!("Regla quitada de este chat:\n- {removed}"),
                Err(e) => e,
            };
            self.command_result(msg, cx);
        } else {
            self.command_result(format!("No se encontró ninguna regla fija que coincida con {sel}."), cx);
        }
    }

    pub(in crate::app) fn save_learned_rule(&mut self, rule: &str, cx: &mut Context<Self>) {
        let clean = rule.trim();
        let dir = self.rule_project_dir();
        if is_general_chat_dir(&dir) {
            self.command_result("Abre un proyecto o usa /pin para guardar una regla en este chat.".into(), cx);
            return;
        }
        let low = clean.to_ascii_lowercase();
        if clean.is_empty() || matches!(low.as_str(), "list" | "listar") {
            let rules = orchestrator_runtime::pinned_rules::load_project_learned_rules(&dir);
            if rules.is_empty() {
                self.command_result(
                    "Usa `/learn <regla>` para guardar una regla permanente del proyecto en `.cockpit/rules/learned.md` (o `/pin <regla>` solo para este chat).".into(),
                    cx,
                );
            } else {
                let list = rules
                    .iter()
                    .enumerate()
                    .map(|(i, r)| format!("{}. {r}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.command_result(
                    format!("Reglas del proyecto (`.cockpit/rules/learned.md`):\n{list}\n\nUsa `/learn rm <#>` para borrar una."),
                    cx,
                );
            }
            return;
        }
        if let Some(rest) = clean
            .strip_prefix("rm ")
            .or_else(|| clean.strip_prefix("borrar "))
            .or_else(|| clean.strip_prefix("quitar "))
        {
            match orchestrator_runtime::pinned_rules::remove_project_learned_rule(&dir, rest.trim()) {
                Ok(Some(removed)) => self.command_result(
                    format!("Regla eliminada de `.cockpit/rules/learned.md`:\n- {removed}"),
                    cx,
                ),
                Ok(None) => self.command_result("No se encontró esa regla en `.cockpit/rules/learned.md`.".into(), cx),
                Err(e) => self.command_result(e, cx),
            }
            return;
        }
        match orchestrator_runtime::pinned_rules::add_project_learned_rule(&dir, clean) {
            Ok(true) => self.command_result(
                format!("Regla del proyecto guardada en `.cockpit/rules/learned.md` (activa en todos los chats y subagentes de este proyecto):\n- {clean}"),
                cx,
            ),
            Ok(false) => self.command_result("Esa regla ya existe en `.cockpit/rules/learned.md`.".into(), cx),
            Err(e) => self.command_result(e, cx),
        }
    }

    pub(in crate::app) fn ask_gemini(&mut self, task: &str, cx: &mut Context<Self>) {
        if task.trim().is_empty() {
            self.command_result("Usa /gemini seguido de la tarea que quieres planificar. Requiere GEMINI_API_KEY.".into(), cx);
            return;
        }
        let task = task.to_string();
        self.command_result("Consultando a Gemini Flash-Lite…".into(), cx);
        cx.spawn(async move |weak, cx| {
            let result = cx.background_executor().spawn(async move { orchestrator_runtime::provider_api::gemini_plan(&task) }).await;
            let _ = weak.update(cx, |this, cx| {
                let output = result.map(|value| format!("{}\n\nUso informado: {}", value["plan"].as_str().unwrap_or_default(), value["usage"])).unwrap_or_else(|error| error);
                this.command_result(output, cx);
            });
        }).detach();
    }

    pub(in crate::app) fn manage_remote(&mut self, args: &str, cx: &mut Context<Self>) {
        if args == "revocar" {
            self.remote_pairing = None;
            self.remote_notice = Some(match &self.remote {
                Some(remote) => remote.revoke_all().map(|_| "Dispositivos revocados.".into()).unwrap_or_else(|error| error),
                None => "El acceso remoto aún no está activo.".into(),
            });
        } else if let Some(rest) = args.strip_prefix("relay") {
            let val = rest.trim();
            if val.eq_ignore_ascii_case("off") || val.eq_ignore_ascii_case("desactivar") {
                let _ = orchestrator_runtime::relay_bridge::save_config(
                    &orchestrator_runtime::relay_bridge::RelayConfig {
                        relay_url: String::new(),
                        enabled: false,
                        managed_disabled: true,
                    },
                );
                orchestrator_runtime::relay_bridge::stop_tunnel();
                self.remote_notice = Some(crate::i18n::t("4G relay disabled (local Wi-Fi only).", "Relay 4G desactivado (solo Wi-Fi LAN).").into());
            } else if val.starts_with("https://") || val.starts_with("http://") {
                let clean = val.trim_end_matches('/').to_string();
                let res = orchestrator_runtime::relay_bridge::save_config(
                    &orchestrator_runtime::relay_bridge::RelayConfig {
                        relay_url: clean.clone(),
                        enabled: true,
                        managed_disabled: false,
                    },
                );
                orchestrator_runtime::relay_bridge::start_tunnel_if_configured(
                    orchestrator_runtime::remote_server::PORT,
                );
                let pub_url = orchestrator_runtime::relay_bridge::public_relay_origin()
                    .unwrap_or(clean);
                self.remote_notice = Some(match res {
                    Ok(()) => crate::i18n::format_text!("4G relay active without external apps · {pub_url}", "Relay 4G activo (sin apps externas): {pub_url}"),
                    Err(e) => crate::i18n::format_text!("Could not save the relay. {e}", "Error guardando relay: {e}"),
                });
            } else {
                let cur = orchestrator_runtime::relay_bridge::public_relay_origin()
                    .unwrap_or_else(|| crate::i18n::t("not configured", "no configurado").into());
                self.remote_notice = Some(crate::i18n::format_text!(
                    "Current 4G relay · {cur}. Use `/remote relay https://tu-worker.workers.dev` or `/remote relay off`.",
                    "Relay 4G actual: {cur}. Usa `/remote relay https://tu-worker.workers.dev` o `/remote relay off`."
                ));
            }
        }
        self.active_modal = Some(ActiveModal::RemotePairing);
        if args != "revocar" {
            self.check_pairing(cx);
        }
        cx.notify();
    }

    pub(in crate::app) fn open_bug_detector(&mut self, cx: &mut Context<Self>) {
        self.bug_copied = false;
        self.bug_copied_id = None;
        self.inbox.reset();
        self.unseen_bug_count = 0;
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::BugReport);
        cx.notify();
    }
}
