//! Tareas asíncronas de fondo de `AgentCockpitApp`: puente de eventos, auto-reanudación y cuotas.
// cockpit-size: Event bridge loop, auto-resume timer, and background polling tasks share one lifecycle over WeakEntity<AgentCockpitApp>.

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
            let is_terminal = |ev: &RuntimeEvent| {
                matches!(
                    ev,
                    RuntimeEvent::Agent(AgentEvent::Completed { .. } | AgentEvent::Error { .. })
                )
            };
            let mut last_flush = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_millis(50))
                .unwrap_or_else(std::time::Instant::now);
            while let Ok(first) = rx.recv_async().await {
                let mut batch = Vec::with_capacity(128);
                let mut all_deltas = is_streaming_delta(&first);
                let mut has_terminal = is_terminal(&first);
                batch.push(first);
                while batch.len() < 512 {
                    match rx.try_recv() {
                        Ok(next) => {
                            all_deltas &= is_streaming_delta(&next);
                            has_terminal |= is_terminal(&next);
                            batch.push(next);
                        }
                        Err(_) => break,
                    }
                }
                // Always preserve GPUI frame budget under high-frequency streaming or multi-agent
                // tool bursts: coalesce delta-only batches into ~15 FPS (66ms) and non-terminal
                // tool bursts to ~20 FPS (50ms) so clicks/scroll/paint never starve and CPU stays low.
                if !has_terminal {
                    let target_gap = if all_deltas {
                        std::time::Duration::from_millis(66)
                    } else {
                        std::time::Duration::from_millis(50)
                    };
                    if let Some(wait) = target_gap.checked_sub(last_flush.elapsed()) {
                        cx.background_executor().timer(wait).await;
                        while batch.len() < 512 {
                            match rx.try_recv() {
                                Ok(next) => batch.push(next),
                                Err(_) => break,
                            }
                        }
                    }
                }
                let batch_len = batch.len();
                let t0 = std::time::Instant::now();
                let updated = weak_self
                    .update(cx, |this, cx| {
                        this.apply_runtime_events(batch, cx);
                    })
                    .is_ok();
                last_flush = std::time::Instant::now();
                let apply_ms = t0.elapsed().as_millis() as u64;
                if apply_ms >= 250 {
                    cx.background_executor()
                        .spawn(async move {
                            record_ui_stall("apply_runtime_events", apply_ms, batch_len, 0, None);
                        })
                        .detach();
                }
                if !updated {
                    break;
                }
            }
        });

        let _auto_resume_task = cx.spawn(async move |weak_self, cx| {
            // Defer one-time app-data cleanup so startup disk I/O stays completely uncontended
            // across Windows, macOS, and Linux.
            cx.background_executor()
                .timer(std::time::Duration::from_secs(15))
                .await;
            let cleanup_rep = cx
                .background_executor()
                .spawn(async {
                    orchestrator_runtime::bridges::self_heal_helper_binaries();
                    orchestrator_runtime::workspace_state::cleanup_app_data()
                })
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
            let mut last_timer_display_sig: Option<u64> = None;
            let mut last_quota_refresh = std::time::Instant::now();
            let mut last_models_refresh = std::time::Instant::now();
            let mut last_update_check = std::time::Instant::now();
            let mut last_disk_exe_check = std::time::Instant::now();
            let mut last_colab_watchdog = std::time::Instant::now();
            let mut last_proc_poll = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(20))
                .unwrap_or_else(std::time::Instant::now);
            let mut last_child_proc_poll = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(20))
                .unwrap_or_else(std::time::Instant::now);
            let mut last_delegated_poll = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(20))
                .unwrap_or_else(std::time::Instant::now);
            let mut cached_busy_children = std::collections::HashSet::<String>::new();
            let mut last_roblox_probe = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(30))
                .unwrap_or_else(std::time::Instant::now);
            loop {
                let hidden_now = crate::tray::is_hidden_in_tray();
                let agy_active = accounts::agy_login_status().phase.is_active();
                let (unfocused_idle_now, has_running_now, live_subagent_view, imminent_auto_resume) = weak_self
                    .read_with(cx, |this, _| {
                        let now_ts = chrono::Utc::now().timestamp();
                        let running = this.threads.iter().any(|t| t.active_run_id.is_some());
                        let imminent_resume = this.threads.iter().any(|t| {
                            !t.is_trashed()
                                && !t.is_running()
                                && t.auto_resume_at.is_some_and(|ts| ts <= now_ts + 30)
                        });
                        let viewing_running_sub = this.right_panel_open
                            && this.subagent_view.as_deref().is_some_and(|rid| {
                                this.delegated
                                    .iter()
                                    .chain(this.subagent_cache.values())
                                    .any(|s| {
                                        s.run_id == rid
                                            && !matches!(
                                                s.status.as_str(),
                                                "Listo" | "Interrumpido" | "Error"
                                            )
                                    })
                            });
                        (!this.window_active && !running, running, viewing_running_sub, imminent_resume)
                    })
                    .unwrap_or((false, false, false, false));
                let delay = if agy_active {
                    std::time::Duration::from_millis(1200)
                } else if imminent_auto_resume {
                    std::time::Duration::from_secs(2)
                } else if hidden_now && !has_running_now {
                    std::time::Duration::from_secs(20)
                } else if unfocused_idle_now {
                    std::time::Duration::from_secs(15)
                } else if live_subagent_view {
                    std::time::Duration::from_millis(600)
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
                    pending_steer_tids,
                ) = weak_self
                    .read_with(cx, |this, _| {
                        let running = this.threads.iter().any(|t| t.active_run_id.is_some());
                        let waiting_resume = this.threads.iter().any(|t| t.auto_resume_at.is_some());
                        let unfocused_idle = !this.window_active && !running;
                        let pending_steer_tids = if running || !(hidden_after || unfocused_idle) {
                            this.pending_steer_thread_ids()
                        } else {
                            Vec::new()
                        };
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
                                pending_steer_tids,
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
                                Some(
                                    ActiveModal::Usage
                                        | ActiveModal::Quotas
                                        | ActiveModal::Accounts
                                )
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
                            pending_steer_tids,
                        )
                    })
                    .unwrap_or((None, None, false, false, false, false, false, false, Vec::new(), Vec::new()));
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
                    std::time::Duration::from_secs(4)
                } else if has_running_threads {
                    std::time::Duration::from_secs(10)
                } else {
                    std::time::Duration::from_secs(45)
                };
                let poll_procs = !bg_throttled
                    && (has_running_threads || terminal_open)
                    && last_proc_poll.elapsed() >= proc_interval;
                if poll_procs {
                    last_proc_poll = std::time::Instant::now();
                }
                let poll_child_procs = has_running_threads
                    && last_child_proc_poll.elapsed() >= std::time::Duration::from_secs(10);
                if poll_child_procs {
                    last_child_proc_poll = std::time::Instant::now();
                }
                let delegated_interval = if live_subagent_view {
                    std::time::Duration::from_millis(550)
                } else if has_running_threads {
                    std::time::Duration::from_secs(2)
                } else {
                    std::time::Duration::from_secs(12)
                };
                let poll_delegated = (has_running_threads || !bg_throttled)
                    && last_delegated_poll.elapsed() >= delegated_interval;
                if poll_delegated {
                    last_delegated_poll = std::time::Instant::now();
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
                    steer_receipts,
                    persisted_game_mode,
                    bg_done_at,
                ) = cx
                    .background_executor()
                    .spawn(async move {
                        let now = chrono::Utc::now().timestamp();
                        let persisted_game_mode = orchestrator_runtime::offload::is_game_mode();
                        let steer_receipts: Vec<(ThreadId, orchestrator_runtime::coordination::SteerReceipt)> =
                            pending_steer_tids
                                .into_iter()
                                .filter_map(|tid| {
                                    let r = orchestrator_runtime::coordination::take_steer_receipt(
                                        &tid.to_string(),
                                    )?;
                                    Some((tid, r))
                                })
                                .collect();
                        let colab_auto = if check_colab_idle {
                            orchestrator_runtime::colab_runner::check_idle_and_autostop(now)
                        } else {
                            None
                        };
                        let (due, active) = orchestrator_runtime::timers::poll_timers(now);
                        let busy_children = if poll_child_procs {
                            Some(orchestrator_runtime::resource_guard::active_threads_with_child_work())
                        } else {
                            None
                        };
                        let native_live = if !silent_probes.is_empty() {
                            orchestrator_runtime::long_run::probe_threads_native_liveness(
                                &silent_probes,
                            )
                        } else {
                            std::collections::HashMap::new()
                        };
                        let delegated = if poll_delegated {
                            let sessions = orchestrator_runtime::coordination::recent_delegated_sessions(900);
                            let mut steers_map = std::collections::HashMap::new();
                            for s in &sessions {
                                let list = orchestrator_runtime::coordination::read_subagent_steers(&s.run_id);
                                if !list.is_empty() {
                                    steers_map.insert(s.run_id.clone(), list);
                                }
                            }
                            Some((sessions, steers_map))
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
                                steer_receipts,
                                persisted_game_mode,
                                std::time::Instant::now(),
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
                            steer_receipts,
                            persisted_game_mode,
                            std::time::Instant::now(),
                        )
                    })
                    .await;
                let ui_resume_lag_ms = bg_done_at.elapsed().as_millis() as u64;
                if ui_resume_lag_ms >= 400 && !bg_throttled {
                    let diag = weak_self
                        .read_with(cx, |this, _| {
                            let running = this.threads.iter().filter(|t| t.active_run_id.is_some()).count();
                            let modal = this.active_modal.map(|m| format!("{m:?}"));
                            (this.threads.len(), running, modal)
                        })
                        .ok();
                    if let Some((threads_n, running_n, modal)) = diag {
                        cx.background_executor()
                            .spawn(async move {
                                record_ui_stall("main_thread_lag", ui_resume_lag_ms, threads_n, running_n, modal);
                            })
                            .detach();
                    }
                }
                let now_for_timers = chrono::Utc::now().timestamp();
                let has_imminent_timer = active_timers
                    .iter()
                    .any(|t| t.fire_at - now_for_timers <= 120);
                fast_tick = has_auto_resume
                    || has_running_threads
                    || has_imminent_timer
                    || active_procs.as_ref().is_some_and(|p| !p.is_empty());
                let should_refresh_quotas = !crate::showcase_mode()
                    && !bg_throttled
                    && wants_quota_tick
                    && last_quota_refresh.elapsed() >= std::time::Duration::from_secs(60);
                let should_poll_resume_quotas = !crate::showcase_mode()
                    && has_auto_resume
                    && !should_refresh_quotas
                    && last_quota_refresh.elapsed() >= std::time::Duration::from_secs(60);
                if should_refresh_quotas || should_poll_resume_quotas {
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
                if let Some(fresh_busy) = busy_child_threads {
                    cached_busy_children = fresh_busy;
                } else if !has_running_threads {
                    cached_busy_children.clear();
                }
                let busy_child_threads = cached_busy_children.clone();
                let ok = weak_self
                    .update(cx, |this, cx| {
                        if should_refresh_quotas {
                            this.refresh_all_accounts_telemetry(cx);
                        } else if should_poll_resume_quotas {
                            this.refresh_waiting_auto_resume_quotas(cx);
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
                            let active_tid_s = this.active_thread.map(|id| id.to_string());
                            let filtered: Vec<_> = procs
                                .into_iter()
                                .filter(|p| p.thread_id == active_tid_s)
                                .collect();
                            let changed = this.active_processes != filtered;
                            this.active_processes = filtered;
                            changed
                        } else {
                            false
                        };
                        let subagent_panel_visible =
                            this.right_panel_open && this.subagent_view.is_some();
                        let delegated_changed = if let Some((recent_delegated, polled_steers)) = recent_delegated {
                            let steers_changed = polled_steers.iter().any(|(rid, list)| {
                                this.subagent_steers.get(rid) != Some(list)
                            });
                            if steers_changed {
                                for (rid, list) in polled_steers {
                                    this.subagent_steers.insert(rid, list);
                                }
                            }
                            let changed = steers_changed
                                || this.delegated.len() != recent_delegated.len()
                                || this
                                    .delegated
                                    .iter()
                                    .zip(recent_delegated.iter())
                                    .any(|(a, b)| {
                                        a.run_id != b.run_id
                                            || a.status != b.status
                                            || a.activity.len() != b.activity.len()
                                            || a.response_text.len() != b.response_text.len()
                                            || a.thinking_text.len() != b.thinking_text.len()
                                            || a.result_preview.as_deref() != b.result_preview.as_deref()
                                            || (subagent_panel_visible && a.heartbeat_at != b.heartbeat_at)
                                    });
                            if changed {
                                let active_tid_s = this.active_thread.map(|id| id.to_string());
                                for session in &recent_delegated {
                                    let prev_status = this
                                        .subagent_cache
                                        .get(&session.run_id)
                                        .map(|s| s.status.as_str());
                                    let was_known = prev_status.is_some();
                                    let was_active_sub = prev_status.is_some_and(|st| {
                                        !matches!(st, "Listo" | "Interrumpido" | "Error")
                                    });
                                    let is_active_sub = !matches!(
                                        session.status.as_str(),
                                        "Listo" | "Interrumpido" | "Error"
                                    );
                                    if was_active_sub && session.status == "Listo" {
                                        let focused_and_active =
                                            this.window_active && !crate::tray::is_hidden_in_tray();
                                        orchestrator_runtime::ui_sounds::play_for_event(
                                            orchestrator_runtime::ui_sounds::SoundCue::SubagentDone,
                                            focused_and_active,
                                        );
                                    }
                                    this.subagent_cache
                                        .insert(session.run_id.clone(), session.clone());
                                    let md_body = if !session.response_text.trim().is_empty() {
                                        session.response_text.as_str()
                                    } else {
                                        session.result_preview.as_deref().unwrap_or("")
                                    };
                                    if !md_body.trim().is_empty() {
                                        let needs_update = this
                                            .subagent_md_cache
                                            .get(&session.run_id)
                                            .is_none_or(|(prev, _)| prev != md_body);
                                        if needs_update {
                                            let owned = md_body.to_string();
                                            let md_entity =
                                                cx.new(|cx| TextViewState::markdown(&owned, cx));
                                            this.subagent_md_cache
                                                .insert(session.run_id.clone(), (owned, md_entity));
                                        }
                                    }
                                    if !was_known
                                        && is_active_sub
                                        && !bg_throttled
                                        && this.project_hub_dir.is_none()
                                        && active_tid_s.as_deref() == Some(session.thread_id.as_str())
                                        && !this.has_other_right_panel_open()
                                    {
                                        this.set_active_subagent_view(Some(session.run_id.clone()));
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
                                    let saved_ids: std::collections::HashSet<&str> = this
                                        .subagent_views
                                        .values()
                                        .map(String::as_str)
                                        .collect();
                                    this.subagent_cache.retain(|k, _| {
                                        live_ids.contains(k.as_str())
                                            || viewed == Some(k.as_str())
                                            || saved_ids.contains(k.as_str())
                                    });
                                    this.subagent_cache.shrink_to(64);
                                    this.subagent_md_cache
                                        .retain(|k, _| this.subagent_cache.contains_key(k));
                                    this.subagent_md_cache.shrink_to(64);
                                    this.subagent_steers
                                        .retain(|k, _| this.subagent_cache.contains_key(k));
                                    this.subagent_steers.shrink_to(64);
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
                        this.enforce_memory_caps();
                        if !local_dispatches.is_empty() {
                            this.apply_local_dispatches(local_dispatches, cx);
                            this.refresh_active_relays(cx);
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
                        if this.game_mode != persisted_game_mode {
                            this.game_mode = persisted_game_mode;
                        }
                        if !steer_receipts.is_empty() {
                            this.apply_steer_receipts(steer_receipts, cx);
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
                        let timer_display_sig = active_tid_str.as_deref().and_then(|tid| {
                            let mut any = false;
                            let mut sig = 0u64;
                            for t in this.agent_timers.iter().filter(|t| t.thread_id == tid) {
                                any = true;
                                let rem = (t.fire_at - now_for_timers).max(0) as u64;
                                let bucket = if rem >= 3600 { rem / 60 } else { rem };
                                sig = sig.wrapping_mul(31).wrapping_add(bucket);
                            }
                            any.then_some(sig)
                        });
                        let timer_display_changed = timer_display_sig.is_some()
                            && timer_display_sig != last_timer_display_sig;
                        last_timer_display_sig = timer_display_sig;
                        if !suppress_notify
                            && (delegated_changed
                                || roblox_changed
                                || colab_changed
                                || timers_changed
                                || procs_changed
                                || timer_display_changed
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

fn record_ui_stall(
    source: &str,
    stall_ms: u64,
    count: usize,
    running_threads: usize,
    active_modal: Option<String>,
) {
    use std::io::Write;
    let path = orchestrator_runtime::skills::app_data_dir().join("ui_stalls.jsonl");
    if let Ok(meta) = std::fs::metadata(&path)
        && meta.len() > 256 * 1024
    {
        let _ = std::fs::write(&path, b"");
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let line = serde_json::json!({
            "ts": chrono::Utc::now().to_rfc3339(),
            "source": source,
            "stall_ms": stall_ms,
            "count": count,
            "running_threads": running_threads,
            "active_modal": active_modal,
        });
        let _ = writeln!(f, "{line}");
    }
}
