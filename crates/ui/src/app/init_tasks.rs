//! Tareas asíncronas de fondo de `AgentCockpitApp`: puente de eventos, auto-reanudación y cuotas.

use super::*;

pub(in crate::app) fn spawn_app_background_tasks(
    orchestrator: &OrchestratorHandle,
    cx: &mut Context<AgentCockpitApp>,
) -> (Task<()>, Task<()>) {
        let rx = orchestrator.event_rx.clone();
        let _event_bridge_task = cx.spawn(async move |weak_self, cx| {
            let is_streaming_delta = |ev: &RuntimeEvent| {
                matches!(
                    ev,
                    RuntimeEvent::Agent(
                        AgentEvent::MarkdownDelta { .. }
                            | AgentEvent::ThinkingDelta { .. }
                            | AgentEvent::AnsiOutput { .. }
                    )
                )
            };
            while let Ok(first) = rx.recv_async().await {
                let mut batch = Vec::with_capacity(128);
                let mut all_deltas = is_streaming_delta(&first);
                batch.push(first);
                while batch.len() < 512 {
                    match rx.try_recv() {
                        Ok(next) => {
                            all_deltas &= is_streaming_delta(&next);
                            batch.push(next);
                        }
                        Err(_) => break,
                    }
                }
                // Coalesce high-frequency streaming deltas into a ~30 FPS (~33ms) redraw window,
                // while flushing immediately on any non-delta lifecycle event (Completed, Error,
                // ToolActivity, SessionInitialized, etc.) or when >64 events are already queued.
                if all_deltas && batch.len() <= 64 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(33))
                        .await;
                    while batch.len() < 512 {
                        match rx.try_recv() {
                            Ok(next) => batch.push(next),
                            Err(_) => break,
                        }
                    }
                }
                if weak_self
                    .update(cx, |this, cx| {
                        this.apply_runtime_events(batch, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        let _auto_resume_task = cx.spawn(async move |weak_self, cx| {
            // One-time cleanup of stale sessions, orphaned .tmp files, expired non-favorite images (>48h),
            // and old jobs/checkpoints/attachments off the UI thread.
            let cleanup_rep = cx
                .background_executor()
                .spawn(async { orchestrator_runtime::workspace_state::cleanup_app_data() })
                .await;
            if cleanup_rep.pruned_expired_images > 0 {
                let _ = weak_self.update(cx, |this, cx| {
                    this.media_indexed_threads.clear();
                    if let Some(tid) = this.active_thread {
                        this.refresh_thread_images_async(tid, cx);
                    }
                });
            }
            let mut fast_tick = false;
            let mut last_quota_refresh = std::time::Instant::now();
            let mut last_models_refresh = std::time::Instant::now();
            let mut last_update_check = std::time::Instant::now();
            let mut last_disk_exe_check = std::time::Instant::now();
            let mut last_colab_watchdog = std::time::Instant::now();
            let mut last_proc_poll = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(20))
                .unwrap_or_else(std::time::Instant::now);
            let mut last_roblox_probe = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(30))
                .unwrap_or_else(std::time::Instant::now);
            loop {
                let hidden_now = crate::tray::is_hidden_in_tray();
                let agy_active = accounts::agy_login_status().phase.is_active();
                let (unfocused_idle_now, has_running_now) = weak_self
                    .read_with(cx, |this, _| {
                        let running = this.threads.iter().any(|t| t.active_run_id.is_some());
                        (!this.window_active && !running, running)
                    })
                    .unwrap_or((false, false));
                let delay = if agy_active {
                    std::time::Duration::from_millis(1200)
                } else if hidden_now && !has_running_now {
                    std::time::Duration::from_secs(20)
                } else if unfocused_idle_now {
                    std::time::Duration::from_secs(15)
                } else if fast_tick {
                    std::time::Duration::from_millis(2500)
                } else {
                    std::time::Duration::from_secs(8)
                };
                cx.background_executor().timer(delay).await;
                let hidden_after = crate::tray::is_hidden_in_tray();
                let (
                    active_ws,
                    active_tid,
                    has_auto_resume,
                    has_running_threads,
                    terminal_open,
                    rbx_focus,
                    wants_quota_tick,
                    unfocused_idle,
                    silent_probes,
                ) = weak_self
                    .read_with(cx, |this, _| {
                        let running = this.threads.iter().any(|t| t.active_run_id.is_some());
                        let waiting_resume = this.threads.iter().any(|t| t.auto_resume_at.is_some());
                        let unfocused_idle = !this.window_active && !running;
                        let silent_probes: Vec<orchestrator_runtime::long_run::NativeLivenessProbe> =
                            if running {
                                this.threads
                                    .iter()
                                    .filter_map(|th| {
                                        let run_id = th.active_run_id?;
                                        if th.interrupting {
                                            return None;
                                        }
                                        let silence_secs = this
                                            .last_event_at_by_run
                                            .get(&run_id)
                                            .or_else(|| this.turn_started_at.get(&run_id))
                                            .map(|t| t.elapsed().as_secs())
                                            .unwrap_or(0);
                                        if silence_secs < 30 {
                                            return None;
                                        }
                                        let kind = th
                                            .active_turn_ix
                                            .and_then(|ix| th.turns.get(ix))
                                            .map(|u| u.kind)
                                            .unwrap_or(th.last_kind);
                                        let cli_session_id =
                                            th.cli_sessions[kind_slot(kind)].clone()?;
                                        if cli_session_id.trim().is_empty() {
                                            return None;
                                        }
                                        Some(orchestrator_runtime::long_run::NativeLivenessProbe {
                                            thread_id: th.id.to_string(),
                                            kind,
                                            cli_session_id,
                                            working_dir: th.working_dir.clone(),
                                        })
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            };
                        if hidden_after || unfocused_idle {
                            return (
                                None,
                                None,
                                waiting_resume,
                                running,
                                false,
                                false,
                                false,
                                unfocused_idle,
                                silent_probes,
                            );
                        }
                        let ws = this
                            .active_thread_ref()
                            .map(|t| t.working_dir.clone())
                            .unwrap_or_else(|| this.working_dir.clone());
                        let tid = this.active_thread.map(|id| id.to_string());
                        let scoped_ws = (!is_general_chat_dir(&ws)).then_some(ws);
                        let term_vis = this.right_panel_open && this.right_panel_terminal_open;
                        let rbx_focus = (this.right_panel_open && this.right_panel_roblox_open
                            && this.roblox_explorer.mode == roblox_explorer_view::ExplorerMode::Roblox)
                            || this.roblox_explorer.has_roblox_context();
                        let wants_quota = this.quota_dirty
                            || matches!(
                                this.active_modal,
                                Some(ActiveModal::Usage | ActiveModal::Accounts)
                            );
                        (
                            scoped_ws,
                            tid,
                            waiting_resume,
                            running,
                            term_vis,
                            rbx_focus,
                            wants_quota,
                            false,
                            silent_probes,
                        )
                    })
                    .unwrap_or((None, None, false, false, false, false, false, false, Vec::new()));
                let bg_throttled = hidden_after || unfocused_idle;
                let rbx_interval = if rbx_focus {
                    std::time::Duration::from_secs(8)
                } else {
                    std::time::Duration::from_secs(60)
                };
                let probe_roblox = !bg_throttled
                    && (rbx_focus || active_ws.is_some())
                    && last_roblox_probe.elapsed() >= rbx_interval;
                if probe_roblox {
                    last_roblox_probe = std::time::Instant::now();
                }
                let proc_interval = if terminal_open {
                    std::time::Duration::from_secs(3)
                } else if has_running_threads {
                    std::time::Duration::from_secs(6)
                } else {
                    std::time::Duration::from_secs(45)
                };
                let poll_procs = !bg_throttled
                    && (has_running_threads || terminal_open)
                    && last_proc_poll.elapsed() >= proc_interval;
                if poll_procs {
                    last_proc_poll = std::time::Instant::now();
                }
                let check_colab_idle = last_colab_watchdog.elapsed() >= std::time::Duration::from_secs(30);
                if check_colab_idle {
                    last_colab_watchdog = std::time::Instant::now();
                }
                let (
                    recent_delegated,
                    due_timers,
                    active_timers,
                    active_procs,
                    busy_child_threads,
                    native_liveness,
                    roblox_probe,
                    colab_autostopped,
                    local_dispatches,
                    settings_patches,
                    pending_approvals,
                ) = cx
                    .background_executor()
                    .spawn(async move {
                        let now = chrono::Utc::now().timestamp();
                        let colab_auto = if check_colab_idle {
                            orchestrator_runtime::colab_runner::check_idle_and_autostop(now)
                        } else {
                            None
                        };
                        let (due, active) = orchestrator_runtime::timers::poll_timers(now);
                        let busy_children = if has_running_threads {
                            orchestrator_runtime::resource_guard::active_threads_with_child_work()
                        } else {
                            std::collections::HashSet::new()
                        };
                        let native_live = if !silent_probes.is_empty() {
                            orchestrator_runtime::long_run::probe_threads_native_liveness(
                                &silent_probes,
                            )
                        } else {
                            std::collections::HashMap::new()
                        };
                        let delegated = if has_running_threads || !bg_throttled {
                            Some(orchestrator_runtime::coordination::recent_delegated_sessions(900))
                        } else {
                            None
                        };
                        let dispatches = orchestrator_runtime::offload::drain_local_dispatches(6);
                        let patches = orchestrator_runtime::app_settings::drain_patches(12);
                        let approvals = orchestrator_runtime::approvals::list_pending_approvals();
                        if bg_throttled {
                            return (
                                delegated,
                                due,
                                active,
                                None,
                                busy_children,
                                native_live,
                                None,
                                colab_auto,
                                dispatches,
                                patches,
                                approvals,
                            );
                        }
                        let procs = if poll_procs {
                            Some(orchestrator_runtime::resource_guard::active_terminal_processes_scoped(
                                active_ws.as_deref(),
                                active_tid.as_deref(),
                                false,
                            ))
                        } else {
                            None
                        };
                        let rbx = if probe_roblox {
                            let ws_is_rbx = active_ws
                                .as_deref()
                                .is_some_and(orchestrator_runtime::roblox_loop::is_roblox_project);
                            let studio_live = if rbx_focus || ws_is_rbx {
                                orchestrator_runtime::bridges::is_roblox_studio_running()
                            } else {
                                false
                            };
                            Some((studio_live, ws_is_rbx))
                        } else {
                            None
                        };
                        (
                            delegated,
                            due,
                            active,
                            procs,
                            busy_children,
                            native_live,
                            rbx,
                            colab_auto,
                            dispatches,
                            patches,
                            approvals,
                        )
                    })
                    .await;
                fast_tick = has_auto_resume
                    || has_running_threads
                    || !active_timers.is_empty()
                    || active_procs.as_ref().is_some_and(|p| !p.is_empty());
                let should_refresh_quotas = !crate::showcase_mode() && !bg_throttled
                    && wants_quota_tick
                    && last_quota_refresh.elapsed() >= std::time::Duration::from_secs(60);
                if should_refresh_quotas {
                    last_quota_refresh = std::time::Instant::now();
                }
                let should_refresh_models = !crate::showcase_mode()
                    && !bg_throttled
                    && last_models_refresh.elapsed() >= std::time::Duration::from_secs(1800);
                if should_refresh_models {
                    last_models_refresh = std::time::Instant::now();
                }
                let should_check_updates = !crate::showcase_mode()
                    && !bg_throttled
                    && last_update_check.elapsed() >= std::time::Duration::from_secs(600);
                if should_check_updates {
                    last_update_check = std::time::Instant::now();
                }
                let should_check_disk_exe = !crate::showcase_mode()
                    && !bg_throttled
                    && last_disk_exe_check.elapsed() >= std::time::Duration::from_secs(45);
                if should_check_disk_exe {
                    last_disk_exe_check = std::time::Instant::now();
                }
                let ok = weak_self
                    .update(cx, |this, cx| {
                        if should_refresh_quotas {
                            this.refresh_all_accounts_telemetry(cx);
                        }
                        if should_refresh_models {
                            this.sync_discovered_models_async(cx);
                        }
                        if should_check_updates {
                            this.check_for_updates(false, cx);
                        }
                        if should_check_disk_exe {
                            this.tick_disk_binary_update_check(cx);
                        }
                        let procs_changed = if let Some(procs) = active_procs {
                            let changed = this.active_processes != procs;
                            this.active_processes = procs.into_iter().filter(|p| {
                                p.thread_id == this.active_thread.map(|id| id.to_string())
                            }).collect();
                            changed
                        } else {
                            false
                        };
                        let subagent_panel_visible =
                            this.right_panel_open && this.subagent_view.is_some();
                        let delegated_changed = if let Some(recent_delegated) = recent_delegated {
                            let changed = this.delegated.len() != recent_delegated.len()
                                || this
                                    .delegated
                                    .iter()
                                    .zip(recent_delegated.iter())
                                    .any(|(a, b)| {
                                        a.run_id != b.run_id
                                            || a.status != b.status
                                            || a.activity.len() != b.activity.len()
                                            || (subagent_panel_visible && a.heartbeat_at != b.heartbeat_at)
                                    });
                            if changed {
                                let active_tid_s = this.active_thread.map(|id| id.to_string());
                                for session in &recent_delegated {
                                    let was_known = this.subagent_cache.contains_key(&session.run_id);
                                    let is_active_sub = !matches!(
                                        session.status.as_str(),
                                        "Listo" | "Interrumpido" | "Error"
                                    );
                                    this.subagent_cache
                                        .insert(session.run_id.clone(), session.clone());
                                    if !was_known
                                        && is_active_sub
                                        && !bg_throttled
                                        && active_tid_s.as_deref() == Some(session.thread_id.as_str())
                                        && !this.right_panel_changes_open
                                        && !this.right_panel_media_open
                                        && !this.right_panel_roblox_open
                                    {
                                        this.subagent_view = Some(session.run_id.clone());
                                        this.right_panel_open = true;
                                    }
                                }
                                this.delegated = recent_delegated;
                                if this.subagent_cache.len() > 128 {
                                    let live_ids: std::collections::HashSet<&str> = this
                                        .delegated
                                        .iter()
                                        .map(|s| s.run_id.as_str())
                                        .collect();
                                    let viewed = this.subagent_view.as_deref();
                                    this.subagent_cache.retain(|k, _| {
                                        live_ids.contains(k.as_str())
                                            || viewed == Some(k.as_str())
                                    });
                                    this.subagent_cache.shrink_to(64);
                                }
                            }
                            changed
                        } else {
                            false
                        };
                        if has_auto_resume {
                            this.tick_auto_resume(cx);
                        }
                        if has_running_threads || !busy_child_threads.is_empty() {
                            this.tick_long_run_watchdog(
                                &busy_child_threads,
                                &native_liveness,
                                cx,
                            );
                        }
                        if !local_dispatches.is_empty() {
                            this.apply_local_dispatches(local_dispatches, cx);
                        }
                        if !settings_patches.is_empty() {
                            this.apply_settings_patches(settings_patches, cx);
                        }
                        this.apply_pending_approvals(pending_approvals, cx);
                        this.tick_remote_server(cx);
                        if !bg_throttled {
                            this.tick_peers(cx);
                        }
                        this.tick_cloud_and_telemetry(cx);
                        if has_running_threads || !bg_throttled {
                            this.poll_steer_receipts(cx);
                        }
                        let agy_changed = this.tick_agy_login(cx);
                        let suppress_notify = crate::tray::is_hidden_in_tray()
                            || (!this.window_active
                                && !this.threads.iter().any(|t| t.active_run_id.is_some()));
                        let timers_changed = this.agent_timers != active_timers;
                        this.agent_timers = active_timers;
                        for timer in due_timers {
                            this.fire_agent_timer(timer, cx);
                        }
                        let roblox_changed = if let Some((studio_live, ws_is_rbx)) = roblox_probe {
                            let changed = this.roblox_explorer.studio_online != studio_live
                                || this.roblox_explorer.is_roblox_workspace != ws_is_rbx;
                            this.roblox_explorer.studio_online = studio_live;
                            this.roblox_explorer.is_roblox_workspace = ws_is_rbx;
                            changed
                        } else {
                            false
                        };
                        if !bg_throttled
                            && this.right_panel_open
                            && this.right_panel_roblox_open
                            && this.roblox_explorer.mode == roblox_explorer_view::ExplorerMode::Files
                            && !this.roblox_explorer.fs_loading
                            && this.roblox_explorer.fs_root != this.explorer_active_workspace()
                        {
                            this.explorer_refresh_fs(cx);
                        }
                        let colab_changed = if let Some(snap) = colab_autostopped {
                            this.colab_status = snap;
                            this.custom_models = models::load_custom_models();
                            this.colab_notice = Some(
                                crate::i18n::t("Google Colab stopped automatically after inactivity (0.00 CU/hr).", "Auto-stop ejecutado tras inactividad en Google Colab (0.00 CU/hr).")
                                    .into(),
                            );
                            true
                        } else {
                            false
                        };
                        let active_tid_str = this.active_thread.map(|id| id.to_string());
                        let active_has_timer = active_tid_str
                            .as_deref()
                            .is_some_and(|tid| this.agent_timers.iter().any(|t| t.thread_id == tid));
                        if !suppress_notify
                            && (delegated_changed
                                || roblox_changed
                                || colab_changed
                                || timers_changed
                                || procs_changed
                                || active_has_timer
                                || agy_changed)
                        {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        });
        (_event_bridge_task, _auto_resume_task)
}
