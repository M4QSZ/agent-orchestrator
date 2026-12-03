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
                        let md_src = if tu.is_user {
                            tu.user_text.clone()
                        } else {
                            tu.markdown_text.clone()
                        };
                        let md = cx.new(|cx| TextViewState::markdown(&md_src, cx));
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
                            show_diffs: true,
                            frozen_markdown: (!tu.markdown_text.is_empty())
                                .then(|| gpui::SharedString::from(tu.markdown_text.clone())),
                            markdown_text: tu.markdown_text,
                            markdown_state: md,
                            ansi_parser: AnsiParser::new(),
                            ansi_lines: Vec::new(),
                            show_raw: false,
                            tools: tu.tools,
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
                        worktree: None,
                        needs_attention: None,
                        action_plan: None,
                        action_plan_collapsed: false,
                        marathon: None,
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

    pub(in crate::app) fn save_learned_rule(&mut self, rule: &str, cx: &mut Context<Self>) {
        let clean = rule.trim();
        if clean.is_empty() {
            self.command_result(
                "Usa /learn <regla> para guardar una convención en .cockpit/rules/learned.md (se inyecta automático en este repo).".into(),
                cx,
            );
            return;
        }
        let dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let rules_dir = dir.join(".cockpit").join("rules");
        let file_path = rules_dir.join("learned.md");
        if let Err(e) = std::fs::create_dir_all(&rules_dir) {
            self.command_result(format!("No se pudo crear .cockpit/rules: {e}"), cx);
            return;
        }
        let existing = std::fs::read_to_string(&file_path).unwrap_or_default();
        let entry = format!("- {clean}");
        if existing.lines().any(|l| l.trim().eq_ignore_ascii_case(&entry)) {
            self.command_result(format!("Esa regla ya existe en {}", file_path.display()), cx);
            return;
        }
        let mut next = if existing.trim().is_empty() {
            "---\nalwaysApply: true\ndescription: Reglas aprendidas con /learn\n---\n\n# Reglas aprendidas del proyecto\n\n".to_string()
        } else {
            let mut s = existing;
            if !s.ends_with('\n') {
                s.push('\n');
            }
            s
        };
        next.push_str(&entry);
        next.push('\n');
        match orchestrator_runtime::workspace_state::atomic_write_bytes(&file_path, next.as_bytes()) {
            Ok(()) => self.command_result(
                format!("Regla guardada en `.cockpit/rules/learned.md`:\n{entry}"),
                cx,
            ),
            Err(e) => self.command_result(format!("Error guardando regla: {e}"), cx),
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
        self.active_modal = Some(ActiveModal::BugReport);
        cx.notify();
    }
}
