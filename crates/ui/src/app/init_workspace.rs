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
    pub(in crate::app) sidebar_width: f32,
    pub(in crate::app) sidebar_open: bool,
    pub(in crate::app) recents_collapsed: bool,
    pub(in crate::app) sidebar_more_open: bool,
    pub(in crate::app) sidebar_archived_open: bool,
    pub(in crate::app) right_panel_open: bool,
    pub(in crate::app) right_panel_width: f32,
}

pub(in crate::app) fn restore_saved_workspace(
    saved_ws: Option<SavedWorkspaceState>,
    default_dir: PathBuf,
    _cx: &mut Context<AgentCockpitApp>,
) -> RestoredWorkspace {
    if saved_ws.is_some() {
        let _ = general_chat_dir();
    }
    restore_workspace_in(saved_ws, default_dir, &skills::app_data_dir())
}

pub(super) fn unavailable_project(lang: crate::i18n::UiLanguage) -> &'static str {
    crate::i18n::tr(
        lang,
        "Project folder unavailable. Reconnect it or choose a folder before sending.",
        "La carpeta del proyecto no está disponible. Vuelve a conectarla o elige una carpeta antes de enviar.",
    )
}

fn restore_workspace_in(
    saved_ws: Option<SavedWorkspaceState>,
    default_dir: PathBuf,
    data_dir: &Path,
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
            sidebar_width,
            sidebar_open,
            recents_collapsed,
            sidebar_more_open,
            sidebar_archived_open,
            right_panel_open,
            right_panel_width,
        ) = if let Some(mut ws) = saved_ws {
            let now_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let _ = orchestrator_runtime::workspace_state::purge_expired_workspace_items(&mut ws, now_unix);
            let language = crate::i18n::UiLanguage::from_code(&ws.ui_language);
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
                // A disconnected volume must never move a chat and its files to another project.
                let tdir = PathBuf::from(&st.working_dir);
                let available = usable_working_dir(&tdir);
                if !tdir.as_os_str().is_empty() && !is_general_chat_dir(&tdir) && !projs.contains(&tdir) {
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
                    let t_work = if !tu.working_dir.is_empty() {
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
                    if available { read_tasks_jsonl_for_thread(&tdir, tid) } else { None }
                });
                let active_long_run = if available {
                    orchestrator_runtime::long_run::load_run(&tdir, &tid.to_string()).filter(|r| r.active)
                } else {
                    None
                };
                let now_ts = chrono::Utc::now().timestamp();
                let stale_or_crash_resume = st.trashed_at.is_some() || st.auto_resume_at.is_some_and(|ts| ts <= now_ts || unclean_shutdown_turns > 0);
                let (restored_auto_resume_at, restored_auto_resume_prompt) = if !available || stale_or_crash_resume {
                    (None, None)
                } else {
                    (st.auto_resume_at, st.auto_resume_prompt)
                };
                let paused = paused || !available || stale_or_crash_resume;
                let attention_already_dismissed = st.attention_dismissed_turns == Some(turns.len());
                let restored_attention = if attention_already_dismissed {
                    None
                } else {
                    (!available && st.trashed_at.is_none())
                        .then(|| unavailable_project(language).to_owned())
                        .or_else(|| active_long_run.as_ref().map(|_| "Trabajo largo pausado".to_string()))
                        .or_else(|| {
                            stale_or_crash_resume.then(|| {
                                "Pausado tras corte/reinicio para proteger cuota · usa /resume".to_string()
                            })
                        })
                };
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
                    assistant_context: st.assistant_context.clone(),
                    pinned_rules: orchestrator_runtime::pinned_rules::restore_thread_rules_in(
                        data_dir, &tid.to_string(), &st.pinned_rules,
                    ).unwrap_or(st.pinned_rules),
                    worktree: st.worktree,
                    needs_attention: restored_attention,
                    attention_dismissed_turns: st.attention_dismissed_turns,
                    action_plan: restored_action_plan,
                    action_plan_collapsed: st.action_plan_collapsed,
                    marathon: st.marathon,
                    compaction_anchor: st.compaction_anchor,
                    epoch_base_sha: st.epoch_base_sha,
                    anchor_refresh_in_flight: false,
                };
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
                language,
                ws.todos,
                ws.trashed_projects,
                threads,
                active_tid,
                max_uid,
                ws.sidebar_width.unwrap_or(280.0).clamp(270.0, 420.0),
                ws.sidebar_open.unwrap_or(true),
                ws.recents_collapsed,
                ws.sidebar_more_open,
                ws.sidebar_archived_open,
                ws.right_panel_open,
                ws.right_panel_width.unwrap_or(380.0).clamp(260.0, 720.0),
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
                crate::theme::ThemePreset::default(),
                false,
                false,
                true,
                crate::theme::DEFAULT_GLASS_OPACITY_PCT,
                crate::i18n::UiLanguage::Es,
                Vec::new(),
                Vec::new(),
                Vec::new(),
                None,
                1usize,
                280.0,
                true,
                false,
                false,
                false,
                false,
                380.0,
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
            sidebar_width,
            sidebar_open,
            recents_collapsed,
            sidebar_more_open,
            sidebar_archived_open,
            right_panel_open,
            right_panel_width,
        }
}

#[test]
fn offline_project_keeps_its_chat_queue_and_files_when_another_project_is_open() {
    let id = ThreadId::new();
    let root = std::env::temp_dir().join(format!("cockpit-offline-{id}"));
    let (offline, other) = (root.join("A"), root.join("B"));
    std::fs::create_dir_all(&other).unwrap();
    let file = offline.join("privado-A.png");
    let saved: SavedWorkspaceState = serde_json::from_value(serde_json::json!({
        "active_working_dir": other, "open_projects": [offline, other],
        "active_thread_id": id.to_string(), "ui_language": "en", "simple_mode": true,
        "threads": [{
            "id": id.to_string(), "title": "Ficticio", "working_dir": offline,
            "last_kind": AgentKind::CodexCli, "last_model_label": "Test",
            "auto_resume_at": i64::MAX, "auto_resume_prompt": "continuar",
            "draft_text": "borrador A",
            "queued_prompts": [{
                "text": "tarea A", "model_kind": AgentKind::CodexCli,
                "attachments": [{"path": file, "name": "privado-A.png", "size_bytes": 12,
                                  "is_image": true, "compressed": false}]
            }]
        }]
    })).unwrap();
    let restored = restore_workspace_in(Some(saved.clone()), other.clone(), &root);
    let chat = &restored.restored_threads[0];
    assert_eq!(restored.working_dir, other);
    assert_eq!(restored.restored_active_thread, None);
    assert_eq!(chat.working_dir, offline);
    assert!(chat.queue_paused && chat.auto_resume_at.is_none());
    assert_eq!(chat.needs_attention.as_deref(), Some(unavailable_project(crate::i18n::UiLanguage::En)));
    assert_eq!(chat.draft_text, "borrador A");
    assert_eq!(chat.queued_prompts[0].text, "tarea A");
    assert_eq!(chat.queued_prompts[0].attachments[0].path, file);
    assert!(!offline.exists());
    std::fs::create_dir(&offline).unwrap();
    let online = restore_workspace_in(Some(saved), other, &root);
    assert_eq!(online.restored_active_thread, Some(id));
    assert_eq!(online.restored_threads[0].working_dir, offline);
    std::fs::remove_dir_all(root).unwrap();
}


#[test]
fn session_restore_persists_layout_and_suppresses_dismissed_attention() {
    let id = ThreadId::new();
    let root = std::env::temp_dir().join(format!("cockpit-restore-{id}"));
    let proj = root.join("proj");
    let offline = root.join("missing-proj");
    std::fs::create_dir_all(&proj).unwrap();

    let saved: SavedWorkspaceState = serde_json::from_value(serde_json::json!({
        "active_working_dir": proj,
        "open_projects": [proj, offline],
        "active_thread_id": id.to_string(),
        "ui_language": "en",
        "sidebar_width": 210.0,
        "sidebar_open": false,
        "recents_collapsed": true,
        "sidebar_more_open": true,
        "sidebar_archived_open": true,
        "right_panel_open": true,
        "right_panel_width": 440.0,
        "threads": [{
            "id": id.to_string(),
            "title": "Dismissed Offline Chat",
            "working_dir": offline,
            "last_kind": AgentKind::CodexCli,
            "last_model_label": "Test",
            "attention_dismissed_turns": 1,
            "turns": [{
                "id": 1,
                "is_user": false,
                "user_text": "",
                "markdown_text": "Completed response",
                "kind": AgentKind::CodexCli,
                "model_label": "Test",
                "working_dir": offline,
                "was_active": false
            }]
        }]
    }))
    .unwrap();

    let restored = restore_workspace_in(Some(saved), proj.clone(), &root);
    assert!(restored.sidebar_width >= 270.0, "sidebar_width must clamp to >= 270px");
    assert!(!restored.sidebar_open);
    assert!(restored.recents_collapsed);
    assert!(restored.sidebar_more_open);
    assert!(restored.sidebar_archived_open);
    assert!(restored.right_panel_open);
    assert!((restored.right_panel_width - 440.0).abs() < 0.01);
    assert_eq!(restored.restored_threads.len(), 1);
    let th = &restored.restored_threads[0];
    assert_eq!(th.attention_dismissed_turns, Some(1));
    assert!(
        th.needs_attention.is_none(),
        "dismissed attention must not resurrect as unsolicited Ready/Paused on restart"
    );

    let _ = std::fs::remove_dir_all(&root);
}
