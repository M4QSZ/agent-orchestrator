// cockpit-size: La instantánea remota agrupa los campos derivados del mismo estado de la interfaz para mantenerlos coherentes.
use super::*;

impl AgentCockpitApp {
    fn remote_snapshot_fingerprint(&self, pending: &HashMap<ThreadId, usize>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.active_thread.hash(&mut h);
        self.simple_mode.hash(&mut h);
        self.spaces.active.hash(&mut h);
        self.spaces.items.len().hash(&mut h);
        self.theme_preset.id().hash(&mut h);
        self.theme_monochrome_accent.hash(&mut h);
        self.theme_high_contrast.hash(&mut h);
        self.theme_glass.hash(&mut h);
        self.theme_glass_opacity_pct.hash(&mut h);
        self.theme_wallpaper_revision.hash(&mut h);
        self.theme_wallpaper_path.is_some().hash(&mut h);
        self.ui_language.code().hash(&mut h);
        self.open_projects.len().hash(&mut h);
        self.working_dir.hash(&mut h);
        self.pending_approvals.len().hash(&mut h);
        self.subagent_cache.len().hash(&mut h);
        self.avatar_revision.hash(&mut h);
        self.custom_models.len().hash(&mut h);
        self.discovered_models.len().hash(&mut h);
        self.usage_events.len().hash(&mut h);
        let mut pending_total = 0usize;
        let mut pending_xor = 0u64;
        for (tid, cnt) in pending {
            pending_total = pending_total.saturating_add(*cnt);
            let mut th = std::collections::hash_map::DefaultHasher::new();
            tid.hash(&mut th);
            cnt.hash(&mut th);
            pending_xor ^= th.finish();
        }
        pending_total.hash(&mut h);
        pending_xor.hash(&mut h);
        for (k, probe_id) in [
            (AgentKind::ClaudeCode, "claude-sonnet-5-5"),
            (AgentKind::CodexCli, "gpt-6.2-sol"),
            (AgentKind::Antigravity, "gemini-4-neon"),
        ] {
            let logged_in = self.account_telemetry[kind_slot(k)]
                .as_ref()
                .is_some_and(|t| t.logged_in);
            let rem = Self::model_remaining_pct(&self.account_telemetry, k, probe_id)
                .map(|r| r.round() as i32);
            (logged_in, rem).hash(&mut h);
        }
        let active = self.active_thread;
        let mut running_count = 0usize;
        for (i, t) in self
            .threads
            .iter()
            .filter(|t| !t.archived && !t.is_trashed())
            .enumerate()
        {
            if i >= 50 && !t.is_assistant_bot && Some(t.id) != active {
                continue;
            }
            let running = t.is_running();
            if running {
                running_count += 1;
            }
            t.id.hash(&mut h);
            t.title.len().hash(&mut h);
            t.pinned.hash(&mut h);
            running.hash(&mut h);
            t.last_model_label.hash(&mut h);
            if let Some(sel) = t.model_selection.as_ref() {
                sel.id.hash(&mut h);
                sel.automatic.hash(&mut h);
                sel.coordinator.hash(&mut h);
                sel.effort.as_deref().hash(&mut h);
            }
            (t.permission_profile as u8).hash(&mut h);
            t.needs_attention.as_deref().hash(&mut h);
            t.queued_prompts.len().hash(&mut h);
            t.turns.len().hash(&mut h);
            if let Some(last) = t.turns.last() {
                last.id.hash(&mut h);
                last.is_user.hash(&mut h);
                last.user_text.len().hash(&mut h);
                last.markdown_text.len().hash(&mut h);
                last.thinking_text.len().hash(&mut h);
                last.status_reason.as_deref().hash(&mut h);
                last.error_text.as_deref().hash(&mut h);
                last.tools.len().hash(&mut h);
                last.attachments.len().hash(&mut h);
                last.cached_image_paths.len().hash(&mut h);
                last.analyzed_files.len().hash(&mut h);
                last.modified_files.len().hash(&mut h);
                if let Some(plan) = last.task_plan.as_ref() {
                    plan.leaf_counts().hash(&mut h);
                }
                last.usage.total().hash(&mut h);
            }
        }
        running_count.hash(&mut h);
        h.finish()
    }

    /// Arranca una sola tarea event-driven que despierta la UI al instante (<2 ms) cuando llega
    /// cualquier acción remota (`/v1/prompt`, `/v1/steer`, `/v1/stop`, `/v1/thread/config`, `/v1/assistant`),
    /// con 0% CPU en reposo (sin timers ni polling).
    pub(in crate::app) fn ensure_remote_action_wakeup(&mut self, cx: &mut Context<Self>) {
        if self._remote_action_task.is_some() {
            return;
        }
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        let rx = remote.action_wakeup_rx();
        self._remote_action_task = Some(cx.spawn(async move |weak_self, cx| {
            while rx.recv_async().await.is_ok() {
                while rx.try_recv().is_ok() {}
                let ok = weak_self
                    .update(cx, |this, cx| {
                        this.tick_remote_server(cx);
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        }));
    }

    /// Publica el snapshot remoto en hilo de fondo (sin bloquear el hilo UI) con cadencia adaptativa:
    /// inmediata cuando se invalida (`remote_snapshot_fp = None`), ~450 ms en streaming y 4 s en reposo.
    pub(in crate::app) fn publish_remote_snapshot_if_due(&mut self, cx: &mut Context<Self>) {
        use std::sync::atomic::{AtomicBool, Ordering};
        static PUBLISH_INFLIGHT: AtomicBool = AtomicBool::new(false);
        let Some(remote) = self.remote.clone() else { return; };
        if !remote.should_publish_snapshot() {
            return;
        }
        let now = std::time::Instant::now();
        let has_running = self.threads.iter().any(|t| t.is_running());
        let min_gap = if has_running {
            std::time::Duration::from_millis(450)
        } else {
            std::time::Duration::from_secs(4)
        };
        let recently_published = self.remote_snapshot_fp.is_some_and(|(_, ts)| {
            now.saturating_duration_since(ts) < min_gap
        });
        if recently_published {
            return;
        }
        let pending = remote.pending_counts();
        let fp = self.remote_snapshot_fingerprint(&pending);
        let unchanged = self.remote_snapshot_fp.is_some_and(|(prev_fp, ts)| {
            prev_fp == fp && now.saturating_duration_since(ts) < std::time::Duration::from_secs(60)
        });
        if unchanged {
            return;
        }
        if PUBLISH_INFLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            if self.remote_snapshot_fp.is_none() {
                cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(180))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.publish_remote_snapshot_if_due(cx);
                    });
                })
                .detach();
            }
            return;
        }
        {
            {
                {
                    struct PublishGuard;
                    impl Drop for PublishGuard {
                        fn drop(&mut self) {
                            PUBLISH_INFLIGHT.store(false, Ordering::Release);
                        }
                    }
                    struct AttachmentFileSnap {
                        name: String,
                        path: String,
                        is_image: bool,
                        size_bytes: u64,
                    }
                    struct TaskStepSnap {
                        title: String,
                        status: &'static str,
                    }
                    struct TaskPlanSnap {
                        title: Option<String>,
                        done: usize,
                        total: usize,
                        steps: Vec<TaskStepSnap>,
                    }
                    struct ModFileSnap {
                        name: String,
                        path: String,
                        dir: String,
                        summary: Option<String>,
                        added: usize,
                        removed: usize,
                        diff_lines: Vec<String>,
                    }
                    struct TurnSnap {
                        id: usize,
                        user: bool,
                        text: String,
                        thinking: Option<String>,
                        model: String,
                        provider: &'static str,
                        status: Option<String>,
                        error: Option<String>,
                        steps: usize,
                        activity: Vec<String>,
                        tokens: u64,
                        usage_input: u64,
                        usage_output: u64,
                        usage_cache: u64,
                        attachments: Vec<String>,
                        attachment_files: Vec<AttachmentFileSnap>,
                        analyzed_files: Vec<(String, String)>,
                        modified_files: Vec<ModFileSnap>,
                        task_plan: Option<TaskPlanSnap>,
                        subagents: Vec<(String, String, String)>,
                    }
                    struct AssistantSnap {
                        display_name: String,
                        order: Option<usize>,
                        pet_id: Option<String>,
                        accent_rgb: u32,
                        pet_state: &'static str,
                    }
                    struct ThreadSnap {
                        id: ThreadId,
                        title: String,
                        assistant: Option<AssistantSnap>,
                        pinned: bool,
                        working_dir: PathBuf,
                        model: String,
                        provider: &'static str,
                        model_id: Option<String>,
                        model_label: String,
                        model_auto: bool,
                        effort: String,
                        profile: &'static str,
                        running: bool,
                        needs_attention: Option<String>,
                        queued: usize,
                        usage: [u64; 4],
                        turns: Vec<TurnSnap>,
                    }
                    struct ModelSnap {
                        id: String,
                        label: String,
                        kind_display: &'static str,
                        provider: &'static str,
                        is_free: bool,
                        remaining_pct: Option<i32>,
                        efforts: Vec<String>,
                    }

                    fn flatten_task_steps(
                        nodes: &[orchestrator_core::TaskNode],
                        out: &mut Vec<TaskStepSnap>,
                    ) {
                        for n in nodes {
                            if out.len() >= 12 {
                                return;
                            }
                            if n.children.is_empty() {
                                let status = match n.status {
                                    orchestrator_core::TaskStatus::Completed => "completed",
                                    orchestrator_core::TaskStatus::InProgress => "in_progress",
                                    orchestrator_core::TaskStatus::Blocked => "blocked",
                                    orchestrator_core::TaskStatus::Reopened => "reopened",
                                    orchestrator_core::TaskStatus::Pending => "pending",
                                };
                                out.push(TaskStepSnap {
                                    title: clip_chars(&n.title, 100),
                                    status,
                                });
                            } else {
                                flatten_task_steps(&n.children, out);
                            }
                        }
                    }

                    self.remote_snapshot_fp = Some((fp, now));
                    let active = self.active_thread;
                    // Capture lightweight raw snapshots on UI thread; perform all PNG encoding
                    // (zlib level 9), avatar data-URL formatting, and JSON serialization off-thread.
                    let thread_snaps: Vec<ThreadSnap> = self
                        .threads
                        .iter()
                        .filter(|t| !t.archived && !t.is_trashed())
                        .enumerate()
                        .filter(|(i, t)| {
                            *i < 30
                                || t.is_assistant_bot
                                || Some(t.id) == active
                                || t.is_running()
                                || pending.get(&t.id).copied().unwrap_or(0) > 0
                                || t.needs_attention.is_some()
                        })
                        .map(|(_, thread)| {
                            let is_active_thread = Some(thread.id) == active;
                            let text_limit = if is_active_thread { 8_000 } else { 4_500 };
                            let turns = thread
                                .turns
                                .iter()
                                .rev()
                                .take(if is_active_thread { 16 } else { 3 })
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .map(|turn| {
                                    let modified_files = turn
                                        .modified_files
                                        .iter()
                                        .take(16)
                                        .map(|mf| {
                                            let mut added = 0usize;
                                            let mut removed = 0usize;
                                            let mut diff_lines: Vec<String> = Vec::new();
                                            let summary = mf
                                                .snippet
                                                .as_deref()
                                                .map(str::trim)
                                                .filter(|s| !s.is_empty())
                                                .map(|s| {
                                                    for l in s.lines() {
                                                        let is_add = l.starts_with('+') && !l.starts_with("+++");
                                                        let is_del = l.starts_with('-') && !l.starts_with("---");
                                                        if is_add {
                                                            added += 1;
                                                            if diff_lines.len() < 6 {
                                                                diff_lines.push(clip_chars(l, 110));
                                                            }
                                                        } else if is_del {
                                                            removed += 1;
                                                            if diff_lines.len() < 6 {
                                                                diff_lines.push(clip_chars(l, 110));
                                                            }
                                                        }
                                                    }
                                                    let first = s
                                                        .lines()
                                                        .map(str::trim)
                                                        .find(|l| !l.is_empty() && !l.starts_with("@@") && !l.starts_with("+++") && !l.starts_with("---"))
                                                        .unwrap_or(s);
                                                    clip_chars(first, 150)
                                                });
                                            let parent_dir = std::path::Path::new(&mf.path)
                                                .parent()
                                                .map(|p| compact_display_dir(&p.to_string_lossy()))
                                                .unwrap_or_default();
                                            ModFileSnap {
                                                name: short_file_label(&mf.path),
                                                path: mf.path.clone(),
                                                dir: parent_dir,
                                                summary,
                                                added,
                                                removed,
                                                diff_lines,
                                            }
                                        })
                                        .collect();
                                    let analyzed_files = turn
                                        .analyzed_files
                                        .iter()
                                        .take(16)
                                        .map(|p| (short_file_label(p), p.clone()))
                                        .collect();
                                    let mut att_paths: Vec<String> = Vec::new();
                                    let mut attachment_files: Vec<AttachmentFileSnap> = Vec::new();
                                    for att in turn.attachments.iter().take(8) {
                                        let p = att.path.to_string_lossy().to_string();
                                        if !p.is_empty() {
                                            if !att_paths.contains(&p) {
                                                att_paths.push(p.clone());
                                            }
                                            attachment_files.push(AttachmentFileSnap {
                                                name: if att.name.trim().is_empty() {
                                                    short_file_label(&p)
                                                } else {
                                                    att.name.clone()
                                                },
                                                path: p,
                                                is_image: att.is_image,
                                                size_bytes: att.size_bytes,
                                            });
                                        }
                                    }
                                    for img in turn.cached_image_paths.iter().take(6) {
                                        let p = img.to_string_lossy().to_string();
                                        if !p.is_empty() && !att_paths.contains(&p) && att_paths.len() < 10 {
                                            att_paths.push(p);
                                        }
                                    }
                                    let task_plan = turn
                                        .task_plan
                                        .as_ref()
                                        .filter(|p| !p.is_empty())
                                        .map(|p| {
                                            let (done, total) = p.leaf_counts();
                                            let mut steps = Vec::new();
                                            flatten_task_steps(&p.tasks, &mut steps);
                                            TaskPlanSnap {
                                                title: p.title.as_deref().map(|t| clip_chars(t, 90)),
                                                done,
                                                total,
                                                steps,
                                            }
                                        });
                                    let subagents = self
                                        .turn_run_ids
                                        .get(&turn.id)
                                        .map(|rid| {
                                            let mut sessions = self
                                                .subagent_cache
                                                .values()
                                                .filter(|s| {
                                                    s.parent_run.as_deref() == Some(rid.as_str())
                                                })
                                                .collect::<Vec<_>>();
                                            sessions.sort_unstable_by(|a, b| {
                                                a.started_at
                                                    .cmp(&b.started_at)
                                                    .then_with(|| a.run_id.cmp(&b.run_id))
                                            });
                                            sessions
                                                .into_iter()
                                                .take(8)
                                                .map(|s| {
                                                    (
                                                        s.model
                                                            .rsplit('/')
                                                            .next()
                                                            .unwrap_or(&s.model)
                                                            .to_string(),
                                                        s.title.clone(),
                                                        s.status.clone(),
                                                    )
                                                })
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default();
                                    let thinking_clean = turn.thinking_text.trim();
                                    let thinking = (!thinking_clean.is_empty())
                                        .then(|| clip_chars(thinking_clean, 2_400));
                                    TurnSnap {
                                        id: turn.id,
                                        user: turn.is_user,
                                        text: clip_chars(
                                            if turn.is_user {
                                                strip_remote_source_prefix(&turn.user_text).1
                                            } else {
                                                &turn.markdown_text
                                            },
                                            text_limit,
                                        ),
                                        thinking,
                                        model: turn.model_label.clone(),
                                        provider: crate::usage_ring::provider_brand_key(
                                            turn.kind,
                                            &turn.model_label,
                                        ),
                                        status: turn.status_reason.clone(),
                                        error: turn.error_text.clone(),
                                        steps: turn
                                            .tools
                                            .iter()
                                            .filter(|(name, _)| name != STEER_TOOL_KEY)
                                            .count(),
                                        activity: turn
                                            .tools
                                            .iter()
                                            .rev()
                                            .filter(|(name, _)| name != STEER_TOOL_KEY)
                                            .take(12)
                                            .map(|(name, detail)| {
                                                let d = detail.trim();
                                                if d.is_empty() {
                                                    clip_chars(name, 70)
                                                } else {
                                                    let first = d.lines().next().unwrap_or(d).trim();
                                                    format!(
                                                        "{} · {}",
                                                        clip_chars(name, 36),
                                                        clip_chars(first, 64)
                                                    )
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                            .into_iter()
                                            .rev()
                                            .collect(),
                                        tokens: turn.usage.total_for(turn.kind),
                                        usage_input: turn.usage.input,
                                        usage_output: turn.usage.output,
                                        usage_cache: turn.usage.cache,
                                        attachments: att_paths,
                                        attachment_files,
                                        analyzed_files,
                                        modified_files,
                                        task_plan,
                                        subagents,
                                    }
                                })
                                .collect();
                            let assistant = thread
                                .is_assistant_bot
                                .then(|| self.bot_for_thread(thread.id))
                                .flatten()
                                .map(|bot| AssistantSnap {
                                    display_name: bot.display_name().to_string(),
                                    order: self
                                        .assistant_bots
                                        .iter()
                                        .position(|b| b.profile_id == bot.profile_id),
                                    pet_id: bot.pet_id().map(str::to_string),
                                    accent_rgb: bot.accent_rgb_u32(),
                                    pet_state: desktop_pet::live_state(cx, Some(thread), false),
                                });
                            let queued = thread.queued_prompts.len()
                                + pending.get(&thread.id).copied().unwrap_or_default();
                            let sel = thread.model_selection.as_ref();
                            let model_auto = sel
                                .map(routing::auto_enabled)
                                .unwrap_or_else(|| self.auto_mode && self.coordinator_mode);
                            let resolved_m = self.thread_model(thread.id);
                            let model_id = if model_auto || resolved_m.id.trim().is_empty() {
                                None
                            } else {
                                Some(resolved_m.id.clone())
                            };
                            let model_label = if model_auto {
                                thread.last_model_label.clone()
                            } else if !resolved_m.label.trim().is_empty() {
                                resolved_m.label.clone()
                            } else {
                                thread.last_model_label.clone()
                            };
                            let effort = routing::thread_effort(thread)
                                .or_else(|| is_active_thread.then(|| self.effort_choice).flatten())
                                .unwrap_or("auto")
                                .to_string();
                            let profile = match thread.permission_profile {
                                PermissionProfile::AcceptEdits => "AcceptEdits",
                                PermissionProfile::FullAutoBypass => "FullAutoBypass",
                                PermissionProfile::SafeReadOnly => "SafeReadOnly",
                            };
                            let resolved_provider = crate::usage_ring::provider_brand_key(
                                resolved_m.kind,
                                &model_label,
                            );
                            ThreadSnap {
                                id: thread.id,
                                // Preserve totals even when the web transcript is truncated.
                                usage: thread.turns.iter().filter(|turn| !turn.is_user)
                                    .fold([0u64; 4], |mut sum, turn| {
                                        let u = &turn.usage;
                                        sum[0] += u.input;
                                        sum[1] += u.output;
                                        sum[2] += u.cache;
                                        sum[3] += u.total_for(turn.kind);
                                        sum
                                    }),
                                title: clean_remote_thread_title(&thread.title, &thread.turns),
                                assistant,
                                pinned: thread.pinned,
                                working_dir: thread.working_dir.clone(),
                                model: if !model_label.is_empty() {
                                    model_label.clone()
                                } else {
                                    thread.last_model_label.clone()
                                },
                                provider: resolved_provider,
                                model_id,
                                model_label,
                                model_auto,
                                effort,
                                profile,
                                running: thread.is_running(),
                                needs_attention: thread.needs_attention.clone(),
                                queued,
                                turns,
                            }
                        })
                        .collect();
                    let project_dirs = self.remote_project_dirs();
                    let all_avail = self.available_models();
                    let connected_only: Vec<_> = all_avail
                        .iter()
                        .filter(|m| self.is_model_connected_for_picker(m, true))
                        .collect();
                    let picked_models: Vec<&ActiveModel> = if connected_only.is_empty() {
                        all_avail
                            .iter()
                            .filter(|m| {
                                !m.id.starts_with("opencode-go/")
                                    && !m.id.eq_ignore_ascii_case("groq/qwen/qwen3.8-27b")
                            })
                            .take(24)
                            .collect()
                    } else {
                        connected_only.into_iter().take(40).collect()
                    };
                    let model_snaps: Vec<ModelSnap> = picked_models
                        .into_iter()
                        .map(|m| {
                            let provider = match m.kind {
                                AgentKind::ClaudeCode => "Claude",
                                AgentKind::CodexCli => "ChatGPT",
                                AgentKind::Antigravity => "Gemini",
                                AgentKind::OpenCode if m.id.starts_with("github-copilot/") => {
                                    "Copilot"
                                }
                                AgentKind::OpenCode if m.id.starts_with("openrouter/") => {
                                    "OpenRouter"
                                }
                                AgentKind::OpenCode => "Gratis",
                            };
                            let rem =
                                Self::model_remaining_pct(&self.account_telemetry, m.kind, &m.id);
                            let is_free =
                                router::classify_cost_tier(m.kind, &m.id, m.is_free_hint)
                                    == router::CostTier::Free;
                            ModelSnap {
                                id: m.id.clone(),
                                label: m.label.clone(),
                                kind_display: m.kind.display_name(),
                                provider,
                                is_free,
                                remaining_pct: rem.map(|r| r.round() as i32),
                                efforts: m.efforts.clone(),
                            }
                        })
                        .collect();
                    let quota_snaps: Vec<(&'static str, Option<i32>)> = [
                        ("Claude", AgentKind::ClaudeCode, "claude-sonnet-5-5"),
                        ("Codex", AgentKind::CodexCli, "gpt-6.2-sol"),
                        ("Gemini", AgentKind::Antigravity, "gemini-4-neon"),
                    ]
                    .into_iter()
                    .filter_map(|(name, k, probe_id)| {
                        let tel = self.account_telemetry[kind_slot(k)].as_ref()?;
                        if !tel.logged_in {
                            return None;
                        }
                        let rem = Self::model_remaining_pct(&self.account_telemetry, k, probe_id)
                            .map(|r| r.round().clamp(0.0, 100.0) as i32);
                        Some((name, rem))
                    })
                    .collect();
                    let (prof_name, prof_email, _, _) = self.resolved_user_identity();
                    let simple_mode = self.simple_mode;
                    let active_space_id = self.spaces.active;
                    let space_snaps: Vec<(u64, String, String, &'static str)> = self
                        .spaces
                        .items
                        .iter()
                        .map(|sp| {
                            let mode_key = match sp.mode {
                                workspace_state::spaces::SpaceMode::SimpleChat => "chat",
                                workspace_state::spaces::SpaceMode::Work => "work",
                                workspace_state::spaces::SpaceMode::Creative => "creative",
                                workspace_state::spaces::SpaceMode::Programming => "code",
                            };
                            (
                                sp.id,
                                spaces::space_display_name(sp, self.ui_language),
                                sp.icon.clone(),
                                mode_key,
                            )
                        })
                        .collect();
                    let theme_id = self.theme_preset.id().to_string();
                    let theme_monochrome_accent = self.theme_monochrome_accent;
                    let theme_high_contrast = self.theme_high_contrast;
                    let theme_glass = self.theme_glass;
                    let theme_glass_opacity_pct = self.theme_glass_opacity_pct;
                    let theme_wallpaper_path = self.theme_wallpaper_path.clone().filter(|p| p.is_file());
                    let theme_wallpaper_rev = if theme_wallpaper_path.is_some() {
                        self.theme_wallpaper_revision.max(1)
                    } else {
                        0
                    };
                    let user_profile = self.user_profile.clone();
                    let supabase_url = self.cloud_config.url.clone();
                    let supabase_key = self.cloud_config.publishable_key.clone();
                    let usage_tips = self.collect_usage_tips();
                    let pending_approvals = self.pending_approvals.clone();
                    let remote_bg = remote.clone();
                    cx.background_executor()
                        .spawn(async move {
                            let _guard = PublishGuard;
                            let threads: Vec<_> = thread_snaps
                                .into_iter()
                                .map(|thread| {
                                    let turns: Vec<_> = thread
                                        .turns
                                        .into_iter()
                                        .map(|turn| {
                                            let mods: Vec<_> = turn
                                                .modified_files
                                                .into_iter()
                                                .map(|mf| {
                                                    let mut obj = serde_json::json!({
                                                        "name": mf.name,
                                                        "path": mf.path,
                                                    });
                                                    if !mf.dir.is_empty() {
                                                        obj["dir"] = serde_json::json!(mf.dir);
                                                    }
                                                    if let Some(s) = mf.summary {
                                                        obj["summary"] = serde_json::json!(s);
                                                    }
                                                    if mf.added > 0 || mf.removed > 0 {
                                                        obj["added"] = serde_json::json!(mf.added);
                                                        obj["removed"] = serde_json::json!(mf.removed);
                                                        let stat = match (mf.added > 0, mf.removed > 0) {
                                                            (true, true) => format!("+{} -{}", mf.added, mf.removed),
                                                            (true, false) => format!("+{}", mf.added),
                                                            (false, true) => format!("-{}", mf.removed),
                                                            (false, false) => String::new(),
                                                        };
                                                        if !stat.is_empty() {
                                                            obj["stat"] = serde_json::json!(stat);
                                                        }
                                                    }
                                                    if !mf.diff_lines.is_empty() {
                                                        obj["diff_lines"] = serde_json::json!(mf.diff_lines);
                                                    }
                                                    obj
                                                })
                                                .collect();
                                            let analyzed: Vec<_> = turn
                                                .analyzed_files
                                                .into_iter()
                                                .map(|(name, path)| {
                                                    serde_json::json!({
                                                        "name": name,
                                                        "path": path,
                                                    })
                                                })
                                                .collect();
                                            let att_files: Vec<_> = turn
                                                .attachment_files
                                                .into_iter()
                                                .map(|af| {
                                                    serde_json::json!({
                                                        "name": af.name,
                                                        "path": af.path,
                                                        "is_image": af.is_image,
                                                        "size_bytes": af.size_bytes,
                                                    })
                                                })
                                                .collect();
                                            let plan_json = turn.task_plan.map(|tp| {
                                                let steps: Vec<_> = tp
                                                    .steps
                                                    .into_iter()
                                                    .map(|s| {
                                                        serde_json::json!({
                                                            "title": s.title,
                                                            "status": s.status,
                                                        })
                                                    })
                                                    .collect();
                                                serde_json::json!({
                                                    "title": tp.title,
                                                    "done": tp.done,
                                                    "total": tp.total,
                                                    "steps": steps,
                                                })
                                            });
                                            let turn_subs: Vec<_> = turn
                                                .subagents
                                                .into_iter()
                                                .map(|(model, title, status)| {
                                                    serde_json::json!({
                                                        "model": model,
                                                        "title": orchestrator_runtime::coordination::clean_subagent_title(&title),
                                                        "status": status,
                                                    })
                                                })
                                                .collect();
                                            serde_json::json!({
                                                "id": turn.id,
                                                "user": turn.user,
                                                "text": turn.text,
                                                "thinking": turn.thinking,
                                                "model": turn.model,
                                                "provider": turn.provider,
                                                "status": turn.status,
                                                "error": turn.error,
                                                "steps": turn.steps,
                                                // Expose compact tool summaries only. Raw CLI output stays on host.
                                                "activity": turn.activity,
                                                "tokens": turn.tokens,
                                                "usage": {
                                                    "input": turn.usage_input,
                                                    "output": turn.usage_output,
                                                    "cache": turn.usage_cache,
                                                    "total": turn.tokens,
                                                },
                                                "attachments": turn.attachments,
                                                "attachment_files": att_files,
                                                "analyzed_files": analyzed,
                                                "modified_files": mods,
                                                "task_plan": plan_json,
                                                "subagents": turn_subs,
                                            })
                                        })
                                        .collect();
                                    let assistant = thread.assistant;
                                    // Extra keys are additive so older mobile builds keep working seamlessly.
                                    serde_json::json!({
                                        "id": thread.id,
                                        "title": thread.title,
                                        "token_usage": {
                                            "input": thread.usage[0],
                                            "output": thread.usage[1],
                                            "cache": thread.usage[2],
                                            "total": thread.usage[3],
                                        },
                                        "assistant": assistant.as_ref().map(|b| b.display_name.as_str()),
                                        "assistant_order": assistant.as_ref().and_then(|b| b.order),
                                        "assistant_accent": assistant.as_ref().map(|b| format!("#{:06x}", b.accent_rgb)),
                                        "assistant_stride": assistant.as_ref().and_then(|b| b.pet_id.as_deref())
                                            .and_then(|id| desktop_pet::mobile_icon(id, "stride", 0)),
                                        "assistant_head": assistant.as_ref().and_then(|b| desktop_pet::mobile_icon(
                                            b.pet_id.as_deref().unwrap_or_default(), "head", b.accent_rgb,
                                        )),
                                        "assistant_gaze": assistant.as_ref().and_then(|b| b.pet_id.as_deref())
                                            .and_then(|id| desktop_pet::mobile_icon(id, "gaze", 0)),
                                        "assistant_icon": assistant.as_ref().and_then(|b| b.pet_id.as_deref().and_then(|id|
                                            desktop_pet::mobile_icon(id, b.pet_state, b.accent_rgb))),
                                        "pinned": thread.pinned,
                                        "project": thread.working_dir.file_name().and_then(|s| s.to_str()),
                                        "project_path": thread.working_dir.display().to_string(),
                                        "model": thread.model,
                                        "provider": thread.provider,
                                        "model_id": thread.model_id,
                                        "model_label": thread.model_label,
                                        "model_auto": thread.model_auto,
                                        "effort": thread.effort,
                                        "profile": thread.profile,
                                        "running": thread.running,
                                        "needs_attention": thread.needs_attention,
                                        "queued": thread.queued,
                                        "turns": turns,
                                    })
                                })
                                .collect();
                            let projects: Vec<_> = project_dirs
                                .into_iter()
                                .map(|dir| {
                                    serde_json::json!({
                                        "name": dir.file_name().map(|n| n.to_string_lossy().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| dir.display().to_string()),
                                        "path": dir.display().to_string(),
                                    })
                                })
                                .collect();
                            let host = orchestrator_runtime::remote_client::this_device_label();
                            let models: Vec<_> = model_snaps
                                .into_iter()
                                .map(|m| {
                                    serde_json::json!({
                                        "id": m.id,
                                        "label": m.label,
                                        "kind": m.kind_display,
                                        "provider": m.provider,
                                        "free": m.is_free,
                                        "connected": true,
                                        "remaining_pct": m.remaining_pct,
                                        "efforts": m.efforts,
                                    })
                                })
                                .collect();
                            let quotas: Vec<_> = quota_snaps
                                .into_iter()
                                .map(|(name, rem)| {
                                    serde_json::json!({ "name": name, "remaining_pct": rem })
                                })
                                .collect();
                            let spaces_json: Vec<_> = space_snaps
                                .into_iter()
                                .map(|(id, name, icon, mode)| {
                                    serde_json::json!({
                                        "id": id,
                                        "name": name,
                                        "icon": icon,
                                        "mode": mode,
                                    })
                                })
                                .collect();
                            let payload = serde_json::json!({
                                "active": active,
                                "host": host,
                                "simple_mode": simple_mode,
                                "active_space_id": active_space_id,
                                "spaces": spaces_json,
                                "assistant_editor": true,
                                "theme": {
                                    "id": theme_id,
                                    "monochrome_accent": theme_monochrome_accent,
                                    "high_contrast": theme_high_contrast,
                                    "glass": theme_glass,
                                    "glass_opacity_pct": theme_glass_opacity_pct,
                                    "wallpaper_rev": theme_wallpaper_rev,
                                },
                                "user_profile": {
                                    "display_name": prof_name,
                                    "account_email": prof_email,
                                    "avatar_data_url": user_profile.avatar_data_url(),
                                },
                                "cloud_auth": {
                                    "supabase_url": supabase_url,
                                    "supabase_key": supabase_key,
                                },
                                "threads": threads,
                                "projects": projects,
                                "models": models,
                                "quotas": quotas,
                                "resources": orchestrator_runtime::resource_guard::snapshot().label(),
                                "usage": usage_tips,
                                "pending_approvals": pending_approvals,
                            });
                            remote_bg.set_wallpaper_path(theme_wallpaper_path);
                            remote_bg.publish(payload);
                        })
                        .detach();
                }
            }
        }
    }
}
