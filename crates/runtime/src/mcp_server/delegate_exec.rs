//! Ejecución de subagentes delegados con soporte de cascada RLM y worktrees aislados.

use super::*;

// A CLI exit code describes the process. A delegate can exit cleanly after
// explicitly reporting that it did not have the required tools or access.
fn reported_blocker(output: &str) -> bool {
    output.trim_start().starts_with("[COCKPIT_BLOCKED]")
}

const ENGINE_BILLING_COOLDOWN_TTL: std::time::Duration = std::time::Duration::from_secs(600);

fn engine_billing_cooldown_map(
) -> &'static std::sync::Mutex<std::collections::HashMap<orchestrator_core::AgentKind, Instant>> {
    static MAP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<orchestrator_core::AgentKind, Instant>>,
    > = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub(super) fn mark_engine_billing_cooldown(kind: orchestrator_core::AgentKind) {
    if let Ok(mut map) = engine_billing_cooldown_map().lock() {
        map.insert(kind, Instant::now());
    }
}

pub(super) fn is_engine_in_billing_cooldown(kind: orchestrator_core::AgentKind) -> bool {
    let Ok(mut map) = engine_billing_cooldown_map().lock() else {
        return false;
    };
    let now = Instant::now();
    map.retain(|_, ts| now.saturating_duration_since(*ts) < ENGINE_BILLING_COOLDOWN_TTL);
    map.contains_key(&kind)
}

fn agent_kind_slot(kind: orchestrator_core::AgentKind) -> usize {
    match kind {
        orchestrator_core::AgentKind::ClaudeCode => 0,
        orchestrator_core::AgentKind::CodexCli => 1,
        orchestrator_core::AgentKind::Antigravity => 2,
        orchestrator_core::AgentKind::OpenCode => 3,
    }
}

/// Removes engines currently in billing/credit/plan cooldown from live telemetry so
/// `engine:"auto"` immediately skips broken accounts instead of failing first.
pub(super) fn filter_billing_cooled_telemetry(
    tel: &mut [Option<accounts::AccountTelemetry>; 4],
) {
    for kind in [
        orchestrator_core::AgentKind::ClaudeCode,
        orchestrator_core::AgentKind::CodexCli,
        orchestrator_core::AgentKind::Antigravity,
        orchestrator_core::AgentKind::OpenCode,
    ] {
        if is_engine_in_billing_cooldown(kind) {
            tel[agent_kind_slot(kind)] = None;
        }
    }
}

/// Detects non-retryable account/subscription/billing/credit/auth failures on a delegated subagent
/// engine so Cockpit can automatically fail over to another healthy engine instead of failing.
fn is_fatal_account_or_billing_error(output: &str) -> bool {
    let low = output.to_ascii_lowercase();
    if [
        "can't use your claude",
        "cannot use your claude",
        "plan has ended",
        "payment is past due",
        "account can't receive replies",
        "oauth session expired",
        "credit balance is too low",
        "credits balance is too low",
        "out of ai credits",
        "no ai credits",
        "insufficient credits",
        "purchase more credits",
        "insufficient_quota",
        "quota exceeded",
        "billing hard limit",
        "not logged in",
        "please run `claude login`",
        "authentication failed",
        "not enabled for your plan",
        "upgrade your plan",
    ]
    .iter()
    .any(|needle| low.contains(needle))
    {
        return true;
    }
    low.contains("ai credits") && (low.contains("too low") || low.contains("exhausted"))
}

fn is_invalid_model_selection_error(output: &str) -> bool {
    let low = output.to_ascii_lowercase();
    low.contains("invalid model selection")
        || low.contains("not recognized as a known model")
        || low.contains("model unavailable")
        || low.contains("model not found")
        || low.contains("unsupported model")
        || low.contains("unknown model")
}

fn pick_fallback_delegate_target(
    excluded_kinds: &[orchestrator_core::AgentKind],
    task: &str,
    read_only: bool,
    proxy: Option<&str>,
) -> Option<(orchestrator_core::AgentKind, String, String)> {
    let mut tel = collect_live_telemetry_array_cached(proxy);
    filter_billing_cooled_telemetry(&mut tel);
    for &kind in excluded_kinds {
        tel[agent_kind_slot(kind)] = None;
    }
    let bench = router::load_benchmarks();
    let disc = models::load_discovered_models();
    router::pick_auto_subagent_for(task, read_only, &tel, &bench, &disc)
        .filter(|(k, _, _)| !excluded_kinds.contains(k))
}

#[test]
fn delegate_blocker_is_an_explicit_status_not_a_keyword_search() {
    assert!(reported_blocker("  [COCKPIT_BLOCKED] Missing file access."));
    assert!(!reported_blocker("Verified handling of [COCKPIT_BLOCKED]"));
    assert!(!reported_blocker("No blockers."));
    assert!(is_fatal_account_or_billing_error(
        "Error: Claude Code can't use your Claude subscription, usually because your plan has ended or a payment is past due"
    ));
    assert!(is_fatal_account_or_billing_error(
        "Error: Claude Code can't use your Claude Pro plan with this bridge"
    ));
    assert!(is_fatal_account_or_billing_error(
        "Error: AI credits balance is too low to run this model"
    ));
    assert!(!is_fatal_account_or_billing_error("error[E0308]: mismatched types"));
}

pub(super) fn execute_delegate_run(mut p: DelegateRunParams) -> DelegateRunOutcome {
    let mut cascade_note: Option<String> = None;
    if p.cascade_enabled {
        let tel = collect_live_telemetry_array_cached(p.spec.proxy_url.as_deref());
        let bench = router::load_benchmarks();
        let disc = models::load_discovered_models();
        if let Some(plan) = router::build_rlm_cascade_plan(
            &p.task_text,
            p.read_only,
            p.kind,
            &p.model,
            &tel,
            &bench,
            &disc,
        ) {
            let mut draft_spec = p.spec.clone();
            draft_spec.kind = plan.draft_kind;
            draft_spec.model = Some(plan.draft_model.clone());
            let draft_timeout = (p.timeout_secs / 2).clamp(20, 90);
            let draft_started = Instant::now();
            if let Ok(draft_res) = agent_runner::run_delegated_subagent(draft_spec, draft_timeout) {
                let draft_elapsed = draft_started.elapsed().as_millis() as u64;
                let draft_clean = !draft_res.output.trim().is_empty()
                    && !draft_res.output.starts_with("Error:")
                    && !draft_res.output.contains("[Error:")
                    && !draft_res.output.contains("[Subagente detenido");
                let draft_ok = !draft_res.timed_out && !reported_blocker(&draft_res.output)
                    && ((draft_res.exit_code == Some(0)
                    && (draft_clean
                        || !draft_res.modified_files.is_empty()
                        || (!draft_res.tool_steps.is_empty()
                            && !draft_res.output.starts_with("Error:")
                            && !draft_res.output.contains("[Error:"))))
                    || (draft_clean && !draft_res.modified_files.is_empty()));
                if !draft_ok && is_fatal_account_or_billing_error(&draft_res.output) {
                    mark_engine_billing_cooldown(plan.draft_kind);
                }
                let verify_err = if draft_ok && !p.read_only {
                    p.verify_cmd
                        .as_deref()
                        .and_then(|cmd| run_verify_cmd_quiet(&p.spec.working_dir, cmd).err())
                } else {
                    None
                };
                match router::should_escalate_cascade(
                    draft_ok,
                    &draft_res.output,
                    &draft_res.modified_files,
                    p.read_only,
                    verify_err.as_deref(),
                ) {
                    None => {
                        let mut store = router::load_benchmarks();
                        router::record_turn_observation_for_task(
                            &mut store,
                            plan.draft_kind,
                            &plan.draft_model,
                            &plan.draft_model,
                            draft_elapsed,
                            draft_res.input_tokens + draft_res.output_tokens,
                            true,
                            None,
                            Some(p.delegate_task_class),
                        );
                        let _ = router::save_benchmarks(&store);
                        crate::telemetry::append_trajectory_trace(&crate::telemetry::TrajectoryTrace {
                            ts_utc: chrono::Utc::now().timestamp(),
                            engine: format!("{:?}", plan.draft_kind).to_ascii_lowercase(),
                            model: plan.draft_model.clone(),
                            task_class: format!("{:?}", p.delegate_task_class),
                            read_only: p.read_only,
                            tool_sequence: draft_res.tool_names.clone(),
                            tool_failures: draft_res.tool_failures,
                            thinking_chars: draft_res.thinking_chars,
                            thinking_aborted: draft_res.thinking_aborted,
                            loop_aborted: draft_res.loop_aborted,
                            modified_files_count: draft_res.modified_files.len(),
                            input_tokens: draft_res.input_tokens,
                            output_tokens: draft_res.output_tokens,
                            latency_ms: draft_elapsed,
                            cost_usd: draft_res.cost_usd,
                            success: true,
                            failure_signature: None,
                        });
                        let mut report = format!(
                            "[RLM-Cascade: aceptado en draft ({}) · 0 cuota Pro/Plus · {} ms]\n",
                            plan.draft_model, draft_elapsed
                        );
                        if !draft_res.modified_files.is_empty() {
                            report.push_str(&format!(
                                "Archivos modificados: {}\n",
                                draft_res.modified_files.join(", ")
                            ));
                        }
                        if p.verify_cmd.is_some() {
                            report.push_str("Verificación: OK\n");
                        }
                        if draft_res.output.chars().count() > 2_800 {
                            let clipped: String = draft_res.output.chars().take(2_800).collect();
                            report.push_str(&clipped);
                            report.push_str("\n…[draft output truncado]");
                        } else {
                            report.push_str(&draft_res.output);
                        }
                        return DelegateRunOutcome {
                            ok: true,
                            timed_out: false,
                            report,
                            modified_files: draft_res.modified_files,
                            analyzed_files: draft_res.analyzed_files,
                            tool_steps: draft_res.tool_steps,
                            input_tokens: draft_res.input_tokens,
                            output_tokens: draft_res.output_tokens,
                            elapsed_ms: draft_elapsed,
                        };
                    }
                    Some(escalate_reason) => {
                        cascade_note = Some(format!(
                            "RLM-Cascade escaló de {} a {} ({escalate_reason})",
                            plan.draft_model, plan.flagship_model
                        ));
                        let draft_snippet: String = draft_res.output.chars().take(1200).collect();
                        let extra_err = verify_err
                            .as_deref()
                            .map(|e| format!("\nError de verificación:\n{e}"))
                            .unwrap_or_default();
                        p.spec.prompt = format!(
                            "{}\n\n[RLM-Cascade · Intento previo de {} escalado: {}]\nResumen previo:\n{}{}",
                            p.spec.prompt, plan.draft_model, escalate_reason, draft_snippet, extra_err
                        );
                    }
                }
            }
        }
    }
    let _ = &cascade_note;

    let started = Instant::now();
    let spec_backup_for_failover = p.spec.clone();
    match agent_runner::run_delegated_subagent(p.spec, p.timeout_secs) {
        Ok(res) => {
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let total_tok = res.input_tokens + res.output_tokens;
            let mut store = router::load_benchmarks();
            let has_clean_output = !res.output.trim().is_empty()
                && !res.output.starts_with("Error:")
                && !res.output.contains("[Error:")
                && !res.output.contains("[Subagente detenido");
            let blocked = reported_blocker(&res.output);
            let ok = !res.timed_out && !blocked && ((res.exit_code == Some(0)
                && (has_clean_output
                    || !res.modified_files.is_empty()
                    || (!res.tool_steps.is_empty()
                        && !res.output.starts_with("Error:")
                        && !res.output.contains("[Error:"))))
                || (has_clean_output && !res.modified_files.is_empty()));
            // Automatic multi-hop failover if the selected subagent engine failed immediately due
            // to low AI credits, rejected subscription/plan, billing/past-due, or expired OAuth
            // (with 0 edits). Records each broken engine in a short billing cooldown so subsequent
            // `engine:"auto"` calls skip it immediately.
            let fatal_billing = is_fatal_account_or_billing_error(&res.output);
            let invalid_model = is_invalid_model_selection_error(&res.output);
            if !ok
                && res.modified_files.is_empty()
                && (fatal_billing || invalid_model)
            {
                if fatal_billing {
                    mark_engine_billing_cooldown(p.kind);
                } else if p.kind == orchestrator_core::AgentKind::Antigravity {
                    crate::accounts::invalidate_agy_models_cache();
                }
                let mut excluded_kinds = vec![p.kind];
                let mut total_fb_elapsed = 0u64;
                for _attempt in 0..3 {
                    let Some((fb_kind, fb_model, fb_why)) = pick_fallback_delegate_target(
                        &excluded_kinds,
                        &p.task_text,
                        p.read_only,
                        spec_backup_for_failover.proxy_url.as_deref(),
                    ) else {
                        break;
                    };
                    excluded_kinds.push(fb_kind);
                    let mut fb_spec = spec_backup_for_failover.clone();
                    fb_spec.kind = fb_kind;
                    fb_spec.model = Some(fb_model.clone());
                    let fb_started = Instant::now();
                    let Ok(fb_res) = agent_runner::run_delegated_subagent(fb_spec, p.timeout_secs)
                    else {
                        continue;
                    };
                    let fb_elapsed = fb_started.elapsed().as_millis() as u64;
                    total_fb_elapsed = total_fb_elapsed.saturating_add(fb_elapsed);
                    let fb_clean = !fb_res.output.trim().is_empty()
                        && !fb_res.output.starts_with("Error:")
                        && !fb_res.output.contains("[Error:")
                        && !fb_res.output.contains("[Subagente detenido");
                    let fb_ok = !fb_res.timed_out
                        && !reported_blocker(&fb_res.output)
                        && ((fb_res.exit_code == Some(0)
                            && (fb_clean || !fb_res.modified_files.is_empty()))
                            || (fb_clean && !fb_res.modified_files.is_empty()));
                    if fb_ok {
                        let header = format!(
                            "[Subagente: {} ({}) · Failover automático desde {} ({fb_why}) · {}ms · tok: {} in / {} out]",
                            fb_kind.display_name(),
                            fb_model,
                            p.kind.display_name(),
                            fb_elapsed,
                            fb_res.input_tokens,
                            fb_res.output_tokens,
                        );
                        return DelegateRunOutcome {
                            ok: true,
                            timed_out: false,
                            report: format_delegated_report(&header, p.read_only, &fb_res),
                            modified_files: fb_res.modified_files,
                            analyzed_files: fb_res.analyzed_files,
                            tool_steps: fb_res.tool_steps,
                            input_tokens: fb_res.input_tokens,
                            output_tokens: fb_res.output_tokens,
                            elapsed_ms: elapsed_ms + total_fb_elapsed,
                        };
                    }
                    if fb_res.modified_files.is_empty()
                        && is_fatal_account_or_billing_error(&fb_res.output)
                    {
                        mark_engine_billing_cooldown(fb_kind);
                        continue;
                    }
                    break;
                }
            }
            router::record_turn_observation_for_task(
                &mut store,
                p.kind,
                &p.model,
                &p.model,
                elapsed_ms,
                total_tok,
                ok,
                if ok { None } else { Some(format!("exit {:?}", res.exit_code)) },
                Some(p.delegate_task_class),
            );
            let _ = router::save_benchmarks(&store);
            let failure_sig = crate::telemetry::classify_failure_signature(
                &res.tool_names,
                res.tool_failures,
                res.thinking_aborted,
                res.loop_aborted,
                res.timed_out,
                ok,
            );
            crate::telemetry::append_trajectory_trace(&crate::telemetry::TrajectoryTrace {
                ts_utc: chrono::Utc::now().timestamp(),
                engine: format!("{:?}", p.kind).to_ascii_lowercase(),
                model: p.model.clone(),
                task_class: format!("{:?}", p.delegate_task_class),
                read_only: p.read_only,
                tool_sequence: res.tool_names.clone(),
                tool_failures: res.tool_failures,
                thinking_chars: res.thinking_chars,
                thinking_aborted: res.thinking_aborted,
                loop_aborted: res.loop_aborted,
                modified_files_count: res.modified_files.len(),
                input_tokens: res.input_tokens,
                output_tokens: res.output_tokens,
                latency_ms: elapsed_ms,
                cost_usd: res.cost_usd,
                success: ok,
                failure_signature: failure_sig,
            });

            let worktree_note = if let Some(wt) = p.active_worktree.take() {
                match crate::worktree::diff_summary(&wt.worktree_path, &wt.base_branch) {
                    Ok(diff) if diff.files.is_empty() && res.modified_files.is_empty() => {
                        let _ = crate::worktree::remove_worktree(&wt, true);
                        "\n\n[Worktree aislado: sin cambios en disco; worktree limpio eliminado]".to_string()
                    }
                    Ok(diff) => {
                        let files_list = diff
                            .files
                            .iter()
                            .take(10)
                            .map(|f| format!("{} (+{}/-{})", f.path, f.additions, f.deletions))
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!(
                            "\n\n[Worktree aislado]\nRama: {} (base: {})\nRuta: {}\nDiff: +{} / -{} ({})",
                            wt.branch,
                            wt.base_branch,
                            wt.worktree_path.display(),
                            diff.total_additions,
                            diff.total_deletions,
                            if files_list.is_empty() { "sin archivos".into() } else { files_list }
                        )
                    }
                    Err(e) => format!(
                        "\n\n[Worktree aislado]\nRama: {}\nRuta: {}\n(diff_summary falló: {e})",
                        wt.branch,
                        wt.worktree_path.display()
                    ),
                }
            } else {
                String::new()
            };

            let cost_txt = res
                .cost_usd
                .map(|c| format!(" · ${c:.4}"))
                .unwrap_or_default();
            let auto_note = p
                .auto_reason
                .map(|r| format!(" · Auto: {r}"))
                .unwrap_or_default();
            let mode_txt = if p.read_only { "solo lectura" } else { "edición" };
            let mod_txt = if res.modified_files.is_empty() {
                String::new()
            } else {
                format!(" · {} editados", res.modified_files.len())
            };
            let is_timeout = res.timed_out
                || (res.exit_code.is_none()
                    && elapsed_ms >= p.timeout_secs.saturating_mul(1000).saturating_sub(500));
            let fail_banner = if !ok {
                if is_timeout {
                    let files_note = if res.modified_files.is_empty() {
                        String::new()
                    } else {
                        format!(" · ya editó: {}", res.modified_files.join(", "))
                    };
                    let tip = if p.background {
                        "divide la subtarea o pasa timeout_secs hasta 1200"
                    } else {
                        "usa background: true (hasta 1200s sin límite RPC de 180s) o divide la subtarea"
                    };
                    Some(format!(
                        "[Timeout tras {}s{files_note} — {tip}]",
                        p.timeout_secs
                    ))
                } else if blocked {
                    Some("[Subagente bloqueado]".to_string())
                } else if let Some(err_line) = res
                    .output
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|l| l.starts_with("[Error:") || l.starts_with("Error:"))
                {
                    let short: String = err_line.chars().take(180).collect();
                    Some(format!("{short} [Salida {:?}]", res.exit_code))
                } else {
                    Some(format!("[Salida sin éxito ({:?})]", res.exit_code))
                }
            } else {
                None
            };
            let header = format!(
                "[Subagente: {} ({}){} · modo: {}{} · {}ms · tok: {} in / {} out{}]",
                p.kind.display_name(),
                p.model,
                auto_note,
                mode_txt,
                mod_txt,
                elapsed_ms,
                res.input_tokens,
                res.output_tokens,
                cost_txt
            );
            let header_with_status = match fail_banner {
                Some(banner) => format!("{header}\n{banner}"),
                None => header,
            };
            let report = format!(
                "{}{}",
                format_delegated_report(&header_with_status, p.read_only, &res),
                worktree_note
            );
            DelegateRunOutcome {
                ok,
                timed_out: is_timeout,
                report,
                modified_files: res.modified_files,
                analyzed_files: res.analyzed_files,
                tool_steps: res.tool_steps,
                input_tokens: res.input_tokens,
                output_tokens: res.output_tokens,
                elapsed_ms,
            }
        }
        Err(e) => {
            if let Some(wt) = p.active_worktree.take() {
                let _ = crate::worktree::remove_worktree(&wt, true);
            }
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let mut store = router::load_benchmarks();
            router::record_turn_observation_for_task(
                &mut store,
                p.kind,
                &p.model,
                &p.model,
                elapsed_ms,
                0,
                false,
                Some(e.to_string()),
                Some(p.delegate_task_class),
            );
            let _ = router::save_benchmarks(&store);
            crate::telemetry::append_trajectory_trace(&crate::telemetry::TrajectoryTrace {
                ts_utc: chrono::Utc::now().timestamp(),
                engine: format!("{:?}", p.kind).to_ascii_lowercase(),
                model: p.model.clone(),
                task_class: format!("{:?}", p.delegate_task_class),
                read_only: p.read_only,
                tool_sequence: Vec::new(),
                tool_failures: 1,
                thinking_chars: 0,
                thinking_aborted: false,
                loop_aborted: false,
                modified_files_count: 0,
                input_tokens: 0,
                output_tokens: 0,
                latency_ms: elapsed_ms,
                cost_usd: None,
                success: false,
                failure_signature: Some("spawn_or_runtime_error".into()),
            });
            DelegateRunOutcome {
                ok: false,
                timed_out: false,
                report: format!("Delegation to {} ({}) failed: {e}", p.kind.display_name(), p.model),
                modified_files: Vec::new(),
                analyzed_files: Vec::new(),
                tool_steps: Vec::new(),
                input_tokens: 0,
                output_tokens: 0,
                elapsed_ms,
            }
        }
    }
}

