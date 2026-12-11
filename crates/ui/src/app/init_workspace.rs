//! Restauración del estado guardado del espacio de trabajo, proyectos e hilos al iniciar Cockpit.

use super::*;

pub(in crate::app) struct RestoredWorkspace {
    pub(in crate::app) working_dir: PathBuf,
    pub(in crate::app) open_projects: Vec<PathBuf>,
    pub(in crate::app) project_sections: Vec<ProjectSection>,
    pub(in crate::app) collapsed_folders: HashSet<PathBuf>,
    pub(in crate::app) new_chat_draft: String,
    pub(in crate::app) selected_model_ix: usize,
    pub(in crate::app) auto_mode: bool,
    pub(in crate::app) coordinator_mode: bool,
    pub(in crate::app) auto_include_go: bool,
    pub(in crate::app) simple_mode: bool,
    pub(in crate::app) simple_fast_mode: bool,
    pub(in crate::app) enter_starts_new_line: bool,
    pub(in crate::app) theme_preset: crate::theme::ThemePreset,
    pub(in crate::app) theme_monochrome_accent: bool,
    pub(in crate::app) theme_high_contrast: bool,
    pub(in crate::app) theme_glass: bool,
    pub(in crate::app) theme_glass_opacity_pct: u8,
    pub(in crate::app) ui_language: crate::i18n::UiLanguage,
    pub(in crate::app) todos: Vec<orchestrator_runtime::workspace_state::TodoItem>,
    pub(in crate::app) trashed_projects: Vec<orchestrator_runtime::workspace_state::TrashedProject>,
    pub(in crate::app) restored_threads: Vec<ChatThread>,
    pub(in crate::app) restored_active_thread: Option<ThreadId>,
    pub(in crate::app) next_turn_uid: usize,
}

pub(in crate::app) fn restore_saved_workspace(
    saved_ws: Option<SavedWorkspaceState>,
    default_dir: PathBuf,
    _cx: &mut Context<AgentCockpitApp>,
) -> RestoredWorkspace {
        let (
            working_dir,
            open_projects,
            project_sections,
            collapsed_folders,
            new_chat_draft,
            selected_model_ix,
            auto_mode,
            coordinator_mode,
            auto_include_go,
            simple_mode,
            simple_fast_mode,
            enter_starts_new_line,
            theme_preset,
            theme_monochrome_accent,
            theme_high_contrast,
            theme_glass,
            theme_glass_opacity_pct,
            ui_language,
            todos,
            trashed_projects,
            restored_threads,
            restored_active_thread,
            next_turn_uid,
        ) = if let Some(mut ws) = saved_ws {
            let now_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let _ = orchestrator_runtime::workspace_state::purge_expired_workspace_items(&mut ws, now_unix);
            let _ = general_chat_dir();
            let mut projs: Vec<PathBuf> = ws
                .open_projects
                .into_iter()
                .map(PathBuf::from)
                .filter(|p| usable_working_dir(p) && !is_general_chat_dir(p))
                .collect();
            let active_dir = if !ws.active_working_dir.is_empty()
                && usable_working_dir(Path::new(&ws.active_working_dir))
            {
                PathBuf::from(ws.active_working_dir)
            } else {
                projs.first().cloned().unwrap_or_else(|| default_dir.clone())
            };
            if !is_general_chat_dir(&active_dir) && !projs.contains(&active_dir) {
                projs.insert(0, active_dir.clone());
            }
            let collapsed: HashSet<PathBuf> =
                ws.collapsed_folders.into_iter().map(PathBuf::from).collect();

            let mut max_uid = 1usize;
            let mut unclean_shutdown_turns = 0i32;
            let mut threads = Vec::with_capacity(ws.threads.len());
            for st in ws.threads {
                let tid = AgentId::from_uuid_str(&st.id).unwrap_or_else(ThreadId::new);
                let tdir = if Path::new(&st.working_dir).exists() {
                    PathBuf::from(&st.working_dir)
                } else {
                    active_dir.clone()
                };
                if !is_general_chat_dir(&tdir) && !projs.contains(&tdir) {
                    projs.push(tdir.clone());
                }
                let mut turns = Vec::with_capacity(st.turns.len());
                for tu in st.turns {
                    max_uid = max_uid.max(tu.id + 1);
                    let cleaned_md = if tu.is_user {
                        tu.markdown_text.clone()
                    } else {
                        clean_internal_agent_noise(&tu.markdown_text).0
                    };
                    let interrupted = tu.was_active && tu.error_text.is_none();
                    if interrupted {
                        unclean_shutdown_turns += 1;
                    }
                    let err = if interrupted {
                        Some("Se cerró la app/PC mientras respondía; escribe o reanuda para continuar.".into())
                    } else {
                        tu.error_text
                    };
                    let t_work = if Path::new(&tu.working_dir).exists() {
                        PathBuf::from(tu.working_dir)
                    } else {
                        tdir.clone()
                    };
                    let attachments = if tu.is_user && tu.attachments.is_empty() {
                        attachments::recover_legacy_screenshots(&tu.user_text)
                    } else {
                        tu.attachments.into_iter().map(AttachmentItem::from).collect()
                    };
                    turns.push(ChatTurn {
                        id: tu.id,
                        is_user: tu.is_user,
                        user_text: tu.user_text,
                        attachments,
                        kind: tu.kind,
                        model_label: tu.model_label,
                        working_dir: t_work,
                        status: if interrupted {
                            AgentStatus::Idle
                        } else if err.is_some() {
                            AgentStatus::Error
                        } else {
                            AgentStatus::Completed
                        },
                        status_reason: interrupted.then(|| "Interrumpido al apagarse".into()),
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
                        frozen_markdown: None,
                        markdown_text: cleaned_md,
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
                        error_text: err,
                        cached_image_paths: Vec::new(),
                        show_tasks: false,
                        task_plan: tu.task_plan,
                        compacted_note: None,
                        starred: tu.starred,
                    });
                }
                if let Some(last_plan_turn) = turns
                    .iter_mut()
                    .rev()
                    .find(|tu| tu.task_plan.as_ref().is_some_and(|p| !p.is_empty()))
                {
                    last_plan_turn.show_tasks = !st.action_plan_collapsed;
                }
                let paused = st.queue_paused || !st.queued_prompts.is_empty();
                let queue = st
                    .queued_prompts
                    .into_iter()
                    .map(|qp| QueuedPrompt {
                        text: qp.text,
                        attachments: qp
                            .attachments
                            .into_iter()
                            .map(AttachmentItem::from)
                            .collect(),
                        model_kind: qp.model_kind,
                        model_id: qp.model_id,
                        model_label: qp.model_label,
                        effort: saved_effort(qp.effort.as_deref()),
                        routing_reason: qp.routing_reason,
                    })
                    .collect();
                let restored_action_plan = st.action_plan.or_else(|| {
                    turns
                        .iter()
                        .rev()
                        .find_map(|tu| tu.task_plan.clone().filter(|p| !p.is_empty()))
                }).or_else(|| {
                    read_tasks_jsonl_for_thread(&tdir, tid, false)
                });
                let active_long_run = orchestrator_runtime::long_run::load_run(&tdir, &tid.to_string())
                    .filter(|r| r.active);
                let now_ts = chrono::Utc::now().timestamp();
                let stale_or_crash_resume = st.auto_resume_at.is_some_and(|ts| ts <= now_ts || unclean_shutdown_turns > 0);
                let (restored_auto_resume_at, restored_auto_resume_prompt) = if stale_or_crash_resume {
                    (None, None)
                } else {
                    (st.auto_resume_at, st.auto_resume_prompt)
                };
                let paused = paused || stale_or_crash_resume;
                let restored_attention = active_long_run
                    .as_ref()
                    .map(|_| "Trabajo largo pausado".to_string())
                    .or_else(|| {
                        stale_or_crash_resume.then(|| {
                            "Pausado tras corte/reinicio para proteger cuota · usa /resume".to_string()
                        })
                    });
                if let Some(ref lr) = active_long_run
                    && let Some(last_t) = turns.last_mut().filter(|t| !t.is_user)
                    && last_t.status_reason.is_none()
                {
                    last_t.status_reason = Some(format!(
                        "Trabajo largo pausado ({}/{}) · escribe o usa /resume",
                        lr.iteration, lr.max_iterations
                    ));
                }
                let restored = ChatThread {
                    id: tid,
                    title: strip_recovered_project_prefix(&st.title, &tdir),
                    working_dir: tdir,
                    turns,
                    active_run_id: None,
                    active_turn_ix: None,
                    interrupting: false,
                    last_kind: st.last_kind,
                    last_model_label: st.last_model_label,
                    model_selection: st.model_selection,
                    permission_profile: st.permission_profile.unwrap_or(PermissionProfile::AcceptEdits),
                    cli_sessions: st.cli_sessions,
                    cli_synced_turns: st.cli_synced_turns,
                    cli_epoch_start: st.cli_epoch_start,
                    cli_epoch_lean: st.cli_epoch_lean,
                    compact_pending: st.compact_pending,
                    draft_text: st.draft_text,
                    draft_attachments: Vec::new(),
                    cached_images: Vec::new(),
                    queue_paused: paused,
                    queued_prompts: queue,
                    auto_resume_at: restored_auto_resume_at,
                    auto_resume_prompt: restored_auto_resume_prompt,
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
                    pinned: st.pinned,
                    archived: st.archived,
                    archived_at: st.archived_at,
                    trashed_at: st.trashed_at,
                    is_assistant_bot: st.is_assistant_bot,
                    pinned_rules: st.pinned_rules,
                    worktree: st.worktree,
                    needs_attention: restored_attention,
                    attention_dismissed_turns: None,
                    action_plan: restored_action_plan,
                    action_plan_collapsed: st.action_plan_collapsed,
                    marathon: st.marathon,
                    compaction_anchor: st.compaction_anchor,
                    epoch_base_sha: st.epoch_base_sha,
                    anchor_refresh_in_flight: false,
                };
                if !restored.pinned_rules.is_empty() {
                    orchestrator_runtime::pinned_rules::save_thread_rules(
                        &restored.id.to_string(),
                        &restored.pinned_rules,
                    );
                }
                // Lazy & async image indexing: never run thousands of blocking NTFS stat()
                // calls on the main UI thread during startup when chats have hundreds/thousands of images.
                threads.push(restored);
            }
            if unclean_shutdown_turns > 0 {
                // Blackout / unclean shutdown guard: cancel any persisted auto-resume timers and
                // pause queued prompts across ALL threads so Cockpit never burns Gemini/Sol quota
                // unattended when power returns.
                for th in &mut threads {
                    let had_auto = th.auto_resume_at.take().is_some();
                    th.auto_resume_prompt = None;
                    if had_auto || !th.queued_prompts.is_empty() {
                        th.queue_paused = true;
                        if th.needs_attention.is_none() {
                            th.needs_attention = Some(
                                "Pausado tras corte de energía · usa /resume cuando estés listo".to_string(),
                            );
                        }
                    }
                }
                std::thread::spawn(move || {
                    orchestrator_runtime::telemetry::record_session_crash(
                        "unclean_shutdown",
                        unclean_shutdown_turns,
                        true,
                    );
                });
            }
            let active_tid = ws
                .active_thread_id
                .as_deref()
                .and_then(AgentId::from_uuid_str)
                .filter(|id| {
                    threads
                        .iter()
                        .any(|t| t.id == *id && !t.is_trashed() && usable_working_dir(&t.working_dir))
                });
            (
                active_dir,
                projs,
                ws.project_sections,
                collapsed,
                ws.new_chat_draft,
                ws.selected_model_ix,
                ws.auto_mode,
                ws.coordinator_mode,
                ws.auto_include_go,
                ws.simple_mode,
                ws.simple_fast_mode,
                ws.enter_starts_new_line,
                crate::theme::ThemePreset::from_id(&ws.theme_preset),
                ws.theme_monochrome_accent,
                ws.theme_high_contrast,
                ws.theme_glass,
                crate::theme::clamp_glass_opacity_pct(ws.theme_glass_opacity_pct),
                crate::i18n::UiLanguage::from_code(&ws.ui_language),
                ws.todos,
                ws.trashed_projects,
                threads,
                active_tid,
                max_uid,
            )
        } else {
            (
                default_dir.clone(),
                vec![default_dir],
                Vec::new(),
                HashSet::new(),
                String::new(),
                0usize,
                false,
                false,
                false,
                false,
                false,
                false,
                crate::theme::ThemePreset::CockpitGraphite,
                false,
                false,
                false,
                crate::theme::DEFAULT_GLASS_OPACITY_PCT,
                crate::i18n::UiLanguage::Es,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
                1usize,
            )
        };
        RestoredWorkspace {
            working_dir,
            open_projects,
            project_sections,
            collapsed_folders,
            new_chat_draft,
            selected_model_ix,
            auto_mode,
            coordinator_mode,
            auto_include_go,
            simple_mode,
            simple_fast_mode,
            enter_starts_new_line,
            theme_preset,
            theme_monochrome_accent,
            theme_high_contrast,
            theme_glass,
            theme_glass_opacity_pct,
            ui_language,
            todos,
            trashed_projects,
            restored_threads,
            restored_active_thread,
            next_turn_uid,
        }
}
