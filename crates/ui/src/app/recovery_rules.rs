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
                        pinned_rules: st.pinned_rules,
                        worktree: None,
                        needs_attention: None,
                        attention_dismissed_turns: None,
                        action_plan: None,
                        action_plan_collapsed: false,
                        marathon: None,
                        compaction_anchor: st.compaction_anchor,
                        epoch_base_sha: st.epoch_base_sha,
                        anchor_refresh_in_flight: false,
                    };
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

    pub(in crate::app) fn active_chat_pinned_rules(&self) -> Vec<String> {
        if let Some(th) = self.active_thread_ref() {
            th.pinned_rules.clone()
        } else {
            self.new_chat_pinned_rules.clone()
        }
    }

    pub(in crate::app) fn active_project_learned_rules(&self) -> Vec<String> {
        let dir = if matches!(
            self.active_modal,
            Some(ActiveModal::Projects | ActiveModal::ProjectSettings)
        )
            && let Some(sel) = self.project_modal_selected.clone()
        {
            sel
        } else {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        };
        if is_general_chat_dir(&dir) {
            return Vec::new();
        }
        orchestrator_runtime::pinned_rules::load_project_learned_rules(&dir)
    }

    pub(in crate::app) fn add_pinned_rule(&mut self, rule: &str, cx: &mut Context<Self>) -> Result<bool, String> {
        let Some(clean) = orchestrator_runtime::pinned_rules::normalize_rule(rule) else {
            return Err("Escribe una regla antes de fijarla.".into());
        };
        if let Some(tid) = self.active_thread
            && let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
        {
            if th.pinned_rules.iter().any(|r| r.eq_ignore_ascii_case(&clean)) {
                return Ok(false);
            }
            th.pinned_rules.push(clean);
            th.pinned_rules =
                orchestrator_runtime::pinned_rules::sanitize_rule_list(&th.pinned_rules);
            orchestrator_runtime::pinned_rules::save_thread_rules(&tid.to_string(), &th.pinned_rules);
            self.suggested_pin_rule = None;
            self.save_workspace_snapshot();
            cx.notify();
            return Ok(true);
        }
        if self.new_chat_pinned_rules.iter().any(|r| r.eq_ignore_ascii_case(&clean)) {
            return Ok(false);
        }
        self.new_chat_pinned_rules.push(clean);
        self.new_chat_pinned_rules =
            orchestrator_runtime::pinned_rules::sanitize_rule_list(&self.new_chat_pinned_rules);
        self.suggested_pin_rule = None;
        cx.notify();
        Ok(true)
    }

    pub(in crate::app) fn remove_pinned_rule_at(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<String> {
        if let Some(tid) = self.active_thread
            && let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
        {
            if ix < th.pinned_rules.len() {
                let removed = th.pinned_rules.remove(ix);
                orchestrator_runtime::pinned_rules::save_thread_rules(&tid.to_string(), &th.pinned_rules);
                self.save_workspace_snapshot();
                cx.notify();
                return Some(removed);
            }
            return None;
        }
        if ix < self.new_chat_pinned_rules.len() {
            let removed = self.new_chat_pinned_rules.remove(ix);
            cx.notify();
            return Some(removed);
        }
        None
    }

    pub(in crate::app) fn clear_pinned_rules(&mut self, cx: &mut Context<Self>) -> usize {
        if let Some(tid) = self.active_thread
            && let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
        {
            let count = th.pinned_rules.len();
            th.pinned_rules.clear();
            orchestrator_runtime::pinned_rules::save_thread_rules(&tid.to_string(), &[]);
            self.save_workspace_snapshot();
            cx.notify();
            return count;
        }
        let count = self.new_chat_pinned_rules.len();
        self.new_chat_pinned_rules.clear();
        cx.notify();
        count
    }

    pub(in crate::app) fn promote_pinned_rule_to_project(&mut self, ix: usize, cx: &mut Context<Self>) {
        let dir = if matches!(
            self.active_modal,
            Some(ActiveModal::Projects | ActiveModal::ProjectSettings)
        )
            && let Some(sel) = self.project_modal_selected.clone()
        {
            sel
        } else {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        };
        if is_general_chat_dir(&dir) {
            self.attach_notice = Some("Abre una carpeta de proyecto para guardar reglas globales del proyecto.".into());
            cx.notify();
            return;
        }
        let rules = self.active_chat_pinned_rules();
        let Some(rule) = rules.get(ix).cloned() else {
            return;
        };
        match orchestrator_runtime::pinned_rules::add_project_learned_rule(&dir, &rule) {
            Ok(_) => {
                let _ = self.remove_pinned_rule_at(ix, cx);
                self.attach_notice = Some("Regla movida al proyecto (`.cockpit/rules/learned.md`).".into());
                cx.notify();
            }
            Err(e) => {
                self.attach_notice = Some(e);
                cx.notify();
            }
        }
    }

    pub(in crate::app) fn remove_project_learned_rule_at(&mut self, ix: usize, cx: &mut Context<Self>) {
        let dir = if matches!(
            self.active_modal,
            Some(ActiveModal::Projects | ActiveModal::ProjectSettings)
        )
            && let Some(sel) = self.project_modal_selected.clone()
        {
            sel
        } else {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        };
        let selector = (ix + 1).to_string();
        let _ = orchestrator_runtime::pinned_rules::remove_project_learned_rule(&dir, &selector);
        cx.notify();
    }

    pub(in crate::app) fn submit_pin_rule_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.pin_rule_input.read(cx).value().to_string();
        let clean = raw.trim();
        if clean.is_empty() {
            return;
        }
        let dir = if matches!(
            self.active_modal,
            Some(ActiveModal::Projects | ActiveModal::ProjectSettings)
        )
            && let Some(sel) = self.project_modal_selected.clone()
        {
            sel
        } else {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        };
        if self.pin_rule_scope_project && !is_general_chat_dir(&dir) {
            match orchestrator_runtime::pinned_rules::add_project_learned_rule(&dir, clean) {
                Ok(_) => {
                    self.pin_rule_input.update(cx, |i, cx| i.set_value("", window, cx));
                    cx.notify();
                }
                Err(e) => {
                    self.attach_notice = Some(e);
                    cx.notify();
                }
            }
        } else if self.add_pinned_rule(clean, cx).is_ok() {
            self.pin_rule_input.update(cx, |i, cx| i.set_value("", window, cx));
        }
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
            let n = self.clear_pinned_rules(cx);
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
            let n = self.clear_pinned_rules(cx);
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
        if let Some(ix) = target_ix
            && let Some(removed) = self.remove_pinned_rule_at(ix, cx)
        {
            self.command_result(format!("Regla quitada de este chat:\n- {removed}"), cx);
        } else {
            self.command_result(format!("No se encontró ninguna regla fija que coincida con `{sel}`."), cx);
        }
    }

    pub(in crate::app) fn save_learned_rule(&mut self, rule: &str, cx: &mut Context<Self>) {
        let clean = rule.trim();
        let dir = if matches!(
            self.active_modal,
            Some(ActiveModal::Projects | ActiveModal::ProjectSettings)
        )
            && let Some(sel) = self.project_modal_selected.clone()
        {
            sel
        } else {
            self.active_thread_ref()
                .map(|t| t.working_dir.clone())
                .unwrap_or_else(|| self.working_dir.clone())
        };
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
                self.remote_notice = Some("Relay 4G desactivado (solo Wi-Fi LAN).".into());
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
                    Ok(()) => format!("Relay 4G activo (sin apps externas): {pub_url}"),
                    Err(e) => format!("Error guardando relay: {e}"),
                });
            } else {
                let cur = orchestrator_runtime::relay_bridge::public_relay_origin()
                    .unwrap_or_else(|| "no configurado".into());
                self.remote_notice = Some(format!(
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
        self.unseen_bug_count = 0;
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::BugReport);
        cx.notify();
    }
}
