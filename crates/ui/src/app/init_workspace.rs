//! Restauración del estado guardado del espacio de trabajo, proyectos e hilos al iniciar Cockpit.
// cockpit-size: La restauración de workspace, proyectos, hilos e índices de arranque comparte estado transaccional único en init_workspace.rs.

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
    pub(in crate::app) theme_warm_filter: bool,
    pub(in crate::app) theme_warm_filter_pct: u8,
    pub(in crate::app) sound_enabled: bool,
    pub(in crate::app) sound_pack: orchestrator_runtime::ui_sounds::SoundPack,
    pub(in crate::app) sound_volume_pct: u8,
    pub(in crate::app) sound_only_unfocused: bool,
    pub(in crate::app) sound_micro_ui: bool,
    pub(in crate::app) sound_nav_ui: bool,
    pub(in crate::app) sound_pet_sfx: bool,
    pub(in crate::app) theme_gpu_blur: bool,
    pub(in crate::app) theme_wallpaper_path: Option<PathBuf>,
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

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct PendingRelinks {
    relink_folders: Vec<PendingFolderRelink>,
    move_threads: Vec<PendingThreadMove>,
}

#[derive(serde::Deserialize)]
struct PendingFolderRelink {
    from: String,
    to: String,
}

#[derive(serde::Deserialize)]
struct PendingThreadMove {
    thread_id: String,
    to: String,
}

fn same_workspace_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        let slashed = s.trim().replace('\\', "/");
        let trimmed = if slashed.len() > 1 && !(slashed.len() == 3 && slashed.as_bytes()[1] == b':') {
            slashed.trim_end_matches('/')
        } else {
            slashed.as_str()
        };
        if cfg!(windows) {
            trimmed.to_ascii_lowercase()
        } else {
            trimmed.to_string()
        }
    };
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// Applies one-shot folder relinks and thread moves persisted in `<data_dir>/pending_relinks.json`
/// before workspace restoration, then removes the file so it only runs once.
pub(in crate::app) fn apply_pending_relinks_in(ws: &mut SavedWorkspaceState, data_dir: &Path) -> bool {
    let path = data_dir.join("pending_relinks.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(plan) = serde_json::from_str::<PendingRelinks>(&raw) else {
        let _ = std::fs::remove_file(&path);
        return false;
    };
    let mut changed = false;

    for relink in plan.relink_folders {
        let to_path = Path::new(&relink.to);
        if relink.from.trim().is_empty()
            || same_workspace_path(&relink.from, &relink.to)
            || is_general_chat_dir(to_path)
            || !usable_working_dir(to_path)
        {
            continue;
        }
        let had_to = ws.open_projects.iter().any(|p| same_workspace_path(p, &relink.to));
        let before_open = ws.open_projects.clone();
        if had_to {
            ws.open_projects.retain(|p| !same_workspace_path(p, &relink.from));
        } else {
            for p in &mut ws.open_projects {
                if same_workspace_path(p, &relink.from) {
                    *p = relink.to.clone();
                }
            }
        }
        if ws.open_projects != before_open {
            changed = true;
        }
        for sec in &mut ws.project_sections {
            let sec_has_to = sec.projects.iter().any(|p| same_workspace_path(p, &relink.to));
            let mut sec_touched = false;
            if sec_has_to {
                let before_len = sec.projects.len();
                sec.projects.retain(|p| !same_workspace_path(p, &relink.from));
                sec_touched = sec.projects.len() != before_len;
            } else {
                for p in &mut sec.projects {
                    if same_workspace_path(p, &relink.from) {
                        *p = relink.to.clone();
                        sec_touched = true;
                    }
                }
            }
            if sec_touched {
                sec.collapsed = false;
                changed = true;
            }
        }
        if same_workspace_path(&ws.active_working_dir, &relink.from) {
            ws.active_working_dir = relink.to.clone();
            changed = true;
        }
        for sp in &mut ws.spaces.items {
            if sp
                .last_dir
                .as_deref()
                .is_some_and(|d| same_workspace_path(d, &relink.from))
            {
                sp.last_dir = Some(relink.to.clone());
                changed = true;
            }
        }
        let before_col = ws.collapsed_folders.len();
        ws.collapsed_folders
            .retain(|p| !same_workspace_path(p, &relink.from) && !same_workspace_path(p, &relink.to));
        if ws.collapsed_folders.len() != before_col {
            changed = true;
        }
        let space_keys: Vec<String> = ws
            .spaces
            .projects
            .keys()
            .filter(|k| same_workspace_path(k, &relink.from))
            .cloned()
            .collect();
        for key in space_keys {
            if let Some(owner) = ws.spaces.projects.remove(&key) {
                ws.spaces.projects.entry(relink.to.clone()).or_insert(owner);
                changed = true;
            }
        }
        let icon_keys: Vec<String> = ws
            .spaces
            .project_icons
            .keys()
            .filter(|k| same_workspace_path(k, &relink.from))
            .cloned()
            .collect();
        for key in icon_keys {
            if let Some(icon) = ws.spaces.project_icons.remove(&key) {
                ws.spaces.project_icons.entry(relink.to.clone()).or_insert(icon);
                changed = true;
            }
        }
        for st in &mut ws.threads {
            if st.is_assistant_bot || st.trashed_at.is_some() {
                continue;
            }
            if same_workspace_path(&st.working_dir, &relink.from) {
                st.working_dir = relink.to.clone();
                st.cli_sessions = [None, None, None, None];
                st.compact_pending = !st.turns.is_empty();
                changed = true;
            }
        }
    }

    for mv in plan.move_threads {
        let to_path = Path::new(&mv.to);
        if mv.thread_id.trim().is_empty()
            || is_general_chat_dir(to_path)
            || !usable_working_dir(to_path)
        {
            continue;
        }
        let mut moved_any = false;
        for st in &mut ws.threads {
            if st.is_assistant_bot || st.trashed_at.is_some() {
                continue;
            }
            if st.id.eq_ignore_ascii_case(mv.thread_id.trim())
                && !same_workspace_path(&st.working_dir, &mv.to)
            {
                st.working_dir = mv.to.clone();
                st.cli_sessions = [None, None, None, None];
                st.compact_pending = !st.turns.is_empty();
                moved_any = true;
            }
        }
        if moved_any {
            if !ws.open_projects.iter().any(|p| same_workspace_path(p, &mv.to)) {
                ws.open_projects.push(mv.to.clone());
            }
            ws.collapsed_folders.retain(|p| !same_workspace_path(p, &mv.to));
            for sec in &mut ws.project_sections {
                if sec.projects.iter().any(|p| same_workspace_path(p, &mv.to)) {
                    sec.collapsed = false;
                }
            }
            changed = true;
        }
    }

    let _ = std::fs::remove_file(&path);
    changed
}

#[inline]
fn may_have_internal_agent_noise(text: &str) -> bool {
    text.contains("root agent idle")
        || text.contains("codex_mcp_startup")
        || text.contains("rmcp::transport::worker")
        || (text.contains("> `") && (text.contains(" ERROR ") || text.contains(" WARN ")))
}

fn list_json_filenames_lower(dir: &Path) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".json") {
                set.insert(name);
            }
        }
    }
    set
}

fn load_tasks_jsonl_map(working_dir: &Path) -> HashMap<String, orchestrator_core::TaskPlan> {
    let mut map = HashMap::new();
    let Ok(raw) = std::fs::read_to_string(working_dir.join(".cockpit").join("tasks.jsonl")) else {
        return map;
    };
    for line in raw.lines().rev() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else {
            continue;
        };
        let rec_tid = v
            .get("thread_id")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim();
        if rec_tid.is_empty() || map.contains_key(rec_tid) {
            continue;
        }
        let Some(plan_val) = v.get("plan") else {
            continue;
        };
        let Ok(mut plan) = serde_json::from_value::<orchestrator_core::TaskPlan>(plan_val.clone())
        else {
            continue;
        };
        if plan.is_empty() {
            continue;
        }
        plan.normalize_and_enforce_order();
        map.insert(rec_tid.to_string(), plan);
    }
    map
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
            theme_warm_filter,
            theme_warm_filter_pct,
            sound_enabled,
            sound_pack,
            sound_volume_pct,
            sound_only_unfocused,
            sound_micro_ui,
            sound_nav_ui,
            sound_pet_sfx,
            theme_gpu_blur,
            theme_wallpaper_path,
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
            let _ = apply_pending_relinks_in(&mut ws, data_dir);
            let now_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let _ = orchestrator_runtime::workspace_state::purge_expired_workspace_items(&mut ws, now_unix);
            let language = crate::i18n::UiLanguage::from_code(&ws.ui_language);
            let mut usable_dir_cache: HashMap<PathBuf, bool> = HashMap::new();
            let mut check_usable = |p: &Path| -> bool {
                if let Some(&cached) = usable_dir_cache.get(p) {
                    return cached;
                }
                let ok = usable_working_dir(p);
                usable_dir_cache.insert(p.to_path_buf(), ok);
                ok
            };
            let mut projs: Vec<PathBuf> = Vec::with_capacity(ws.open_projects.len() + 1);
            let mut projs_set: HashSet<PathBuf> = HashSet::with_capacity(ws.open_projects.len() + 1);
            for raw_proj in ws.open_projects {
                let p = PathBuf::from(raw_proj);
                if check_usable(&p) && !is_general_chat_dir(&p) && projs_set.insert(p.clone()) {
                    projs.push(p);
                }
            }
            let active_dir = if !ws.active_working_dir.is_empty()
                && check_usable(Path::new(&ws.active_working_dir))
            {
                PathBuf::from(ws.active_working_dir)
            } else {
                projs.first().cloned().unwrap_or_else(|| default_dir.clone())
            };
            if !is_general_chat_dir(&active_dir) && projs_set.insert(active_dir.clone()) {
                projs.insert(0, active_dir.clone());
            }
            let collapsed: HashSet<PathBuf> =
                ws.collapsed_folders.into_iter().map(PathBuf::from).collect();

            // Pre-indexar archivos de reglas fijas y cachés por carpeta una sola vez en disco
            // para evitar cientos de `stat()`/`open()` redundantes al abrir con muchos chats.
            let existing_rule_files = list_json_filenames_lower(&data_dir.join("pinned_rules"));
            let mut runs_files_by_dir: HashMap<PathBuf, HashSet<String>> = HashMap::new();
            let mut tasks_by_dir: HashMap<PathBuf, HashMap<String, orchestrator_core::TaskPlan>> =
                HashMap::new();

            let mut max_uid = 1usize;
            let mut unclean_shutdown_turns = 0i32;
            let now_ts = chrono::Utc::now().timestamp();
            let mut threads = Vec::with_capacity(ws.threads.len());
            for st in ws.threads {
                let tid = AgentId::from_uuid_str(&st.id).unwrap_or_else(ThreadId::new);
                let tid_str = tid.to_string();
                let tid_json_key = format!("{}.json", tid_str.to_ascii_lowercase());
                // A disconnected volume must never move a chat and its files to another project.
                let tdir = PathBuf::from(&st.working_dir);
                let available = check_usable(&tdir);
                if !tdir.as_os_str().is_empty()
                    && !is_general_chat_dir(&tdir)
                    && projs_set.insert(tdir.clone())
                {
                    projs.push(tdir.clone());
                }
                let mut turns = Vec::with_capacity(st.turns.len());
                let mut thread_interrupted = false;
                for tu in st.turns {
                    max_uid = max_uid.max(tu.id + 1);
                    let cleaned_md = if tu.is_user {
                        tu.markdown_text
                    } else {
                        let base = if may_have_internal_agent_noise(&tu.markdown_text) {
                            clean_internal_agent_noise(&tu.markdown_text).0
                        } else {
                            tu.markdown_text
                        };
                        persistence_mode::strip_silent_placeholder_lines(&base).unwrap_or(base)
                    };
                    let interrupted = tu.was_active && tu.error_text.is_none();
                    if interrupted {
                        unclean_shutdown_turns += 1;
                        thread_interrupted = true;
                    }
                    let err = if interrupted {
                        Some("Se cerró la app/PC mientras respondía; escribe o reanuda para continuar.".into())
                    } else {
                        tu.error_text.filter(|e| {
                            !( !cleaned_md.trim().is_empty()
                                && e.contains("exceeds 500 lines.")
                                && e.contains("[Source size]") )
                        })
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
                let restored_action_plan = st
                    .action_plan
                    .or_else(|| {
                        turns
                            .iter()
                            .rev()
                            .find_map(|tu| tu.task_plan.clone().filter(|p| !p.is_empty()))
                    })
                    .or_else(|| {
                        if available {
                            tasks_by_dir
                                .entry(tdir.clone())
                                .or_insert_with(|| load_tasks_jsonl_map(&tdir))
                                .remove(&tid_str)
                        } else {
                            None
                        }
                    });
                let active_long_run = if available {
                    let has_run_file = runs_files_by_dir
                        .entry(tdir.clone())
                        .or_insert_with(|| {
                            list_json_filenames_lower(&tdir.join(".cockpit").join("runs"))
                        })
                        .contains(&tid_json_key);
                    if has_run_file {
                        orchestrator_runtime::long_run::load_run(&tdir, &tid_str)
                            .filter(|r| r.active)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let stale_or_crash_resume = st.trashed_at.is_some() || st.auto_resume_at.is_some_and(|ts| ts <= now_ts || unclean_shutdown_turns > 0);
                let (restored_auto_resume_at, restored_auto_resume_prompt) = if !available || stale_or_crash_resume {
                    (None, None)
                } else {
                    (st.auto_resume_at, st.auto_resume_prompt)
                };
                let paused = paused || !available || stale_or_crash_resume;
                let last_ai_is_err = turns
                    .iter()
                    .rev()
                    .find(|t| !t.is_user)
                    .is_some_and(|t| t.status == AgentStatus::Error || t.error_text.is_some());
                let attention_already_dismissed = st.attention_dismissed_turns == Some(turns.len());
                let restored_attention =
                    if st.trashed_at.is_some() || st.archived || attention_already_dismissed {
                        None
                    } else {
                        (!available)
                            .then(|| unavailable_project(language).to_owned())
                            .or_else(|| {
                                st.needs_attention
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned)
                            })
                            .or_else(|| {
                                active_long_run
                                    .as_ref()
                                    .map(|_| "Trabajo largo pausado".to_string())
                            })
                            .or_else(|| {
                                stale_or_crash_resume.then(|| {
                                    "Pausado tras corte/reinicio para proteger cuota · usa /resume"
                                        .to_string()
                                })
                            })
                            .or_else(|| {
                                thread_interrupted.then(|| "Interrumpido al apagarse".to_string())
                            })
                            .or_else(|| last_ai_is_err.then(|| "Error".to_string()))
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
                let pinned_rules = if st.pinned_rules.is_empty()
                    && !existing_rule_files.contains(&tid_json_key)
                {
                    Vec::new()
                } else {
                    orchestrator_runtime::pinned_rules::restore_thread_rules_in(
                        data_dir,
                        &tid_str,
                        &st.pinned_rules,
                    )
                    .unwrap_or(st.pinned_rules)
                };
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
                    cli_epoch_bridges: Default::default(),
                    cli_epoch_effort: [None; 4],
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
                    assistant_context: st.assistant_context,
                    pinned_rules,
                    pinned_skills: st.pinned_skills,
                    muted_skills: st.muted_skills,
                    last_active_skills: Vec::new(),
                    worktree: st.worktree,
                    needs_attention: restored_attention,
                    attention_dismissed_turns: st.attention_dismissed_turns,
                    action_plan: restored_action_plan,
                    action_plan_collapsed: st.action_plan_collapsed,
            persistent_mode: st.persistent_mode,
                    marathon: st.marathon,
                    compaction_anchor: st.compaction_anchor,
                    epoch_base_sha: st.epoch_base_sha,
                    anchor_refresh_in_flight: false,
                    starred_count: 0,
                };
                let mut restored = restored;
                restored.recompute_starred_count();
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
                        .any(|t| t.id == *id && !t.is_trashed() && check_usable(&t.working_dir))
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
                ws.theme_warm_filter,
                orchestrator_runtime::app_settings::clamp_warm_filter_pct(ws.theme_warm_filter_pct),
                ws.sound_enabled,
                orchestrator_runtime::ui_sounds::SoundPack::from_id(&ws.sound_pack),
                orchestrator_runtime::ui_sounds::clamp_volume_pct(ws.sound_volume_pct),
                ws.sound_only_unfocused,
                ws.sound_micro_ui,
                ws.sound_nav_ui,
                ws.sound_pet_sfx,
                ws.theme_gpu_blur,
                ws.theme_wallpaper_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_file()),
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
                false,
                orchestrator_runtime::app_settings::DEFAULT_WARM_FILTER_PCT,
                true,
                orchestrator_runtime::ui_sounds::SoundPack::Subtle,
                orchestrator_runtime::ui_sounds::DEFAULT_SOUND_VOLUME_PCT,
                false,
                true,
                true,
                true,
                false,
                None,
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
            theme_warm_filter,
            theme_warm_filter_pct,
            sound_enabled,
            sound_pack,
            sound_volume_pct,
            sound_only_unfocused,
            sound_micro_ui,
            sound_nav_ui,
            sound_pet_sfx,
            theme_gpu_blur,
            theme_wallpaper_path,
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

#[test]
fn pending_relinks_migrates_missing_folder_and_threads_once_on_startup() {
    let tid_old = ThreadId::new();
    let tid_general = ThreadId::new();
    let root = std::env::temp_dir().join(format!("cockpit-relink-{tid_old}"));
    let missing = root.join("old-inertia");
    let real = root.join("real-inertia");
    let general = root.join("agent-orchestrator").join("general-chats");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::create_dir_all(&general).unwrap();

    let relink_file = root.join("pending_relinks.json");
    std::fs::write(
        &relink_file,
        serde_json::json!({
            "relink_folders": [{ "from": missing, "to": real }],
            "move_threads": [{ "thread_id": tid_general.to_string(), "to": real }]
        })
        .to_string(),
    )
    .unwrap();

    let saved: SavedWorkspaceState = serde_json::from_value(serde_json::json!({
        "active_working_dir": missing,
        "open_projects": [missing],
        "collapsed_folders": [missing],
        "project_sections": [{
            "id": "sec-1",
            "name": "Suite",
            "projects": [missing],
            "collapsed": true
        }],
        "threads": [
            {
                "id": tid_old.to_string(),
                "title": "Old folder chat",
                "working_dir": missing,
                "last_kind": AgentKind::Antigravity,
                "last_model_label": "Neon"
            },
            {
                "id": tid_general.to_string(),
                "title": "Hijacked chat",
                "working_dir": general,
                "last_kind": AgentKind::Antigravity,
                "last_model_label": "Neon"
            }
        ]
    }))
    .unwrap();

    let restored = restore_workspace_in(Some(saved), real.clone(), &root);
    assert!(!relink_file.exists(), "pending_relinks.json must be deleted after running once");
    assert_eq!(restored.working_dir, real);
    assert_eq!(restored.open_projects, vec![real.clone()]);
    assert!(!restored.project_sections[0].collapsed);
    assert_eq!(restored.project_sections[0].projects, vec![real.display().to_string()]);
    assert!(!restored.collapsed_folders.contains(&real));
    assert_eq!(restored.restored_threads.len(), 2);
    assert!(restored.restored_threads.iter().all(|t| t.working_dir == real));
    assert!(restored.restored_threads.iter().all(|t| t.needs_attention.is_none()));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn persisted_chat_attention_survives_restart_for_finished_error_and_interrupted_chats() {
    let tid_done = ThreadId::new();
    let tid_err = ThreadId::new();
    let tid_interrupted = ThreadId::new();
    let tid_dismissed = ThreadId::new();
    let root = std::env::temp_dir().join(format!("cockpit-attn-persist-{tid_done}"));
    let proj = root.join("proj");
    std::fs::create_dir_all(&proj).unwrap();

    let saved: SavedWorkspaceState = serde_json::from_value(serde_json::json!({
        "active_working_dir": proj,
        "open_projects": [proj],
        "threads": [
            {
                "id": tid_done.to_string(),
                "title": "Finished Chat",
                "working_dir": proj,
                "last_kind": AgentKind::CodexCli,
                "last_model_label": "Sol",
                "needs_attention": "Terminó",
                "turns": [{
                    "id": 1,
                    "is_user": false,
                    "user_text": "",
                    "markdown_text": "All done",
                    "kind": AgentKind::CodexCli,
                    "model_label": "Sol",
                    "working_dir": proj,
                    "was_active": false
                }]
            },
            {
                "id": tid_err.to_string(),
                "title": "Error Chat",
                "working_dir": proj,
                "last_kind": AgentKind::CodexCli,
                "last_model_label": "Sol",
                "turns": [{
                    "id": 2,
                    "is_user": false,
                    "user_text": "",
                    "markdown_text": "",
                    "kind": AgentKind::CodexCli,
                    "model_label": "Sol",
                    "working_dir": proj,
                    "was_active": false,
                    "error_text": "Rate limit exceeded"
                }]
            },
            {
                "id": tid_interrupted.to_string(),
                "title": "Interrupted Chat",
                "working_dir": proj,
                "last_kind": AgentKind::CodexCli,
                "last_model_label": "Sol",
                "turns": [{
                    "id": 3,
                    "is_user": false,
                    "user_text": "",
                    "markdown_text": "partial...",
                    "kind": AgentKind::CodexCli,
                    "model_label": "Sol",
                    "working_dir": proj,
                    "was_active": true
                }]
            },
            {
                "id": tid_dismissed.to_string(),
                "title": "Dismissed Chat",
                "working_dir": proj,
                "last_kind": AgentKind::CodexCli,
                "last_model_label": "Sol",
                "needs_attention": "Terminó",
                "attention_dismissed_turns": 1,
                "turns": [{
                    "id": 4,
                    "is_user": false,
                    "user_text": "",
                    "markdown_text": "Dismissed reply",
                    "kind": AgentKind::CodexCli,
                    "model_label": "Sol",
                    "working_dir": proj,
                    "was_active": false
                }]
            }
        ]
    }))
    .unwrap();

    let restored = restore_workspace_in(Some(saved), proj.clone(), &root);
    let by_id = |id: ThreadId| {
        restored
            .restored_threads
            .iter()
            .find(|t| t.id == id)
            .expect("thread restored")
    };
    assert_eq!(by_id(tid_done).needs_attention.as_deref(), Some("Terminó"));
    assert_eq!(by_id(tid_err).needs_attention.as_deref(), Some("Error"));
    assert_eq!(
        by_id(tid_interrupted).needs_attention.as_deref(),
        Some("Interrumpido al apagarse")
    );
    assert_eq!(by_id(tid_dismissed).needs_attention, None);

    let _ = std::fs::remove_dir_all(&root);
}
