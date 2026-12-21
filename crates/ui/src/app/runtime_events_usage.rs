//! Manejadores de eventos de actividad de herramientas y contabilización de tokens/cuotas.

use super::*;

fn accumulate_usage(total: &mut accounts::UsageEvent, next: &accounts::UsageEvent) {
    total.input = total.input.saturating_add(next.input);
    total.output = total.output.saturating_add(next.output);
    total.thinking = total.thinking.saturating_add(next.thinking);
    total.cache = total.cache.saturating_add(next.cache);
    total.api_cost_usd += next.api_cost_usd;
    total.latency_ms = total.latency_ms.max(next.latency_ms);
    total.task_category = next.task_category.clone();
}

impl AgentCockpitApp {
    pub(in crate::app) fn finish_usage(&mut self, id: AgentId, succeeded: bool) {
        let Some(mut ev) = self.pending_usage.remove(&id) else { return };
        ev.succeeded = succeeded;
        ev.ts_utc = chrono::Utc::now().timestamp();
        if let Some(start) = self.turn_started_at.get(&id) {
            ev.latency_ms = start.elapsed().as_millis() as u64;
        }
        self.usage_events.push(ev.clone());
        std::thread::spawn(move || accounts::append_usage_event(&ev));
    }

    pub(in crate::app) fn handle_tool_activity_event(
        &mut self,
        agent_id: AgentId,
        tool_name: String,
        summary: String,
        cx: &mut Context<Self>,
    ) -> bool {
                // Skip exact back-to-back duplicate tool events (e.g. ACTIVE + DONE replay).
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id)
                    && thread.turns[turn_ix]
                        .tools
                        .last()
                        .is_some_and(|(n, s)| n == &tool_name && s == &summary)
                {
                    return false;
                }
                let low_sum = summary.to_ascii_lowercase();
                let tool_ok = !(low_sum.contains("error:")
                    || low_sum.contains("failed")
                    || low_sum.contains("denied")
                    || low_sum.contains("falló")
                    || low_sum.contains("exit 1"));
                let now_inst = std::time::Instant::now();
                let tool_latency_ms = self
                    .last_tool_at
                    .insert(agent_id, now_inst)
                    .or_else(|| self.turn_started_at.get(&agent_id).copied())
                    .map(|t| now_inst.saturating_duration_since(t).as_millis() as u64)
                    .unwrap_or(0);
                // Unwrap generic `call_mcp_tool` into actual MCP tool identifier when visible in summary.
                let logged_tool = if tool_name == "call_mcp_tool" {
                    summary
                        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ':' | ',' | '\'' | '"'))
                        .find(|tok| {
                            tok.starts_with("cockpit_")
                                || tok.starts_with("fs_")
                                || tok.starts_with("pc_")
                                || tok.contains("blender")
                                || tok.contains("roblox")
                        })
                        .map(|tok| format!("mcp:{tok}"))
                        .unwrap_or_else(|| tool_name.clone())
                } else {
                    tool_name.clone()
                };
                let low_tool = tool_name.to_ascii_lowercase();
                let maybe_tasks_tool = low_tool.contains("task")
                    || low_tool.contains("step")
                    || low_tool.contains("todo")
                    || low_tool.contains("plan")
                    || low_sum.contains("cockpit_tasks")
                    || low_sum.contains("update_steps");
                let task_sync_tid = if maybe_tasks_tool {
                    self.find_turn_mut(agent_id).map(|(th, _)| th.id)
                } else {
                    None
                };
                if let Some(tid) = task_sync_tid {
                    self.sync_thread_plan_from_tasks_jsonl_async(tid, cx);
                }
                let tool_ev = orchestrator_runtime::telemetry::TelemetryEvent::ToolRun {
                    ts_utc: chrono::Utc::now().timestamp(),
                    tool: logged_tool,
                    model_key: self
                        .find_turn_mut(agent_id)
                        .map(|(th, ix)| format!("{} · {}", kind_short(th.turns[ix].kind), th.turns[ix].model_label))
                        .unwrap_or_else(|| "unknown".into()),
                    ok: tool_ok,
                    latency_ms: tool_latency_ms,
                };
                self.telemetry_events.push(tool_ev.clone());
                std::thread::spawn(move || orchestrator_runtime::telemetry::append_event(&tool_ev));
                if tool_name == "cockpit_settings" {
                    self.tick_settings_ipc(cx);
                }
                if matches!(
                    tool_name.as_str(),
                    "cockpit_add_connection"
                        | "cockpit_toggle_bridge"
                        | "cockpit_remove_connection"
                        | "cockpit_settings"
                        | "cockpit_save_skill"
                        | "cockpit_add_model"
                        | "cockpit_sync_antigravity"
                ) {
                    let dir = self.working_dir.clone();
                    cx.spawn(async move |weak, cx| {
                        let (bs, cb, cm, sk) = cx
                            .background_executor()
                            .spawn(async move {
                                (
                                    bridges::load_state(),
                                    bridges::load_custom_bridges(),
                                    models::load_custom_models(),
                                    skills::discover_skills(&dir),
                                )
                            })
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.bridge_state = bs;
                            this.custom_bridges = cb;
                            this.custom_models = cm;
                            this.skills = sk;
                            cx.notify();
                        });
                    })
                    .detach();
                }
                if tool_name.eq_ignore_ascii_case("checkpoint") {
                    return false;
                }
                let mut mark_md_break = false;
                let mut active_hit = false;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let t_id = thread.id;
                    let turn = &mut thread.turns[turn_ix];
                    if let Some(cleaned) =
                        persistence_mode::strip_silent_placeholder_lines(&turn.markdown_text)
                    {
                        turn.markdown_text = cleaned;
                        turn.markdown_state = None;
                        turn.frozen_markdown = None;
                    }
                    mark_md_break = !turn.markdown_text.trim().is_empty();
                    turn.status_reason = Some(crate::i18n::t("Thinking…", "Pensando…").to_string());
                    if turn.tools.len() >= 160 {
                        turn.tools.drain(..32);
                    }
                    turn.tools.push((tool_name, summary));
                    active_hit = self.active_thread == Some(t_id);
                }
                if mark_md_break {
                    self.pending_md_break.insert(agent_id);
                }
                active_hit
    }

    pub(in crate::app) fn handle_usage_event(
        &mut self,
        agent_id: AgentId,
        input_tokens: u64,
        output_tokens: u64,
        cache_tokens: u64,
        thinking_tokens: u64,
        cost_usd: Option<f64>,
    ) -> bool {
                let mut model_key = None;
                let mut project_name = None;
                let mut task_category: Option<String> = None;
                let mut delta_in = input_tokens;
                let mut delta_out = output_tokens;
                let mut delta_cache = cache_tokens;
                let mut delta_think = thinking_tokens;
                let mut usage_meta: Option<(ThreadId, AgentKind)> = None;
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    let kind = thread.turns[turn_ix].kind;
                    usage_meta = Some((thread.id, kind));
                    model_key = Some(format!(
                        "{} · {}",
                        kind_short(kind),
                        thread.turns[turn_ix].model_label
                    ));
                    project_name = thread
                        .working_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string());
                    let prev_prompt = thread.turns[..turn_ix]
                        .iter()
                        .rev()
                        .find(|t| t.is_user)
                        .map(|t| t.user_text.as_str())
                        .unwrap_or(&thread.title);
                    let turn_tool_names: Vec<String> = thread.turns[turn_ix]
                        .tools
                        .iter()
                        .map(|(n, _)| n.clone())
                        .collect();
                    task_category = Some(
                        accounts::classify_task_category(
                            prev_prompt,
                            project_name.as_deref(),
                            &turn_tool_names,
                        )
                        .to_string(),
                    );
                }
                if let Some((tid, kind)) = usage_meta {
                    // Antigravity (`agy --resume`) and Codex report conversation-lifetime cumulative
                    // counters on resumed sessions. Convert monotonic counters into true per-turn deltas.
                    if matches!(kind, AgentKind::Antigravity | AgentKind::CodexCli)
                        && (input_tokens > 0 || output_tokens > 0 || cache_tokens > 0)
                    {
                        let slot = match kind {
                            AgentKind::ClaudeCode => 0,
                            AgentKind::CodexCli => 1,
                            AgentKind::Antigravity => 2,
                            AgentKind::OpenCode => 3,
                        };
                        let key_pair = (tid, slot);
                        if let Some(&(pi, po, pc, pt)) = self.last_cumulative_usage.get(&key_pair)
                            && input_tokens >= pi
                            && output_tokens >= po
                            && cache_tokens >= pc
                        {
                            delta_in = input_tokens.saturating_sub(pi);
                            delta_out = output_tokens.saturating_sub(po);
                            delta_cache = cache_tokens.saturating_sub(pc);
                            delta_think = thinking_tokens.saturating_sub(pt);
                        }
                        self.last_cumulative_usage.insert(
                            key_pair,
                            (input_tokens, output_tokens, cache_tokens, thinking_tokens),
                        );
                    }
                }
                if let Some((thread, turn_ix)) = self.find_turn_mut(agent_id) {
                    for u in [&mut thread.turns[turn_ix].usage, &mut thread.usage] {
                        u.input += delta_in;
                        u.output += delta_out;
                        u.cache += delta_cache;
                        u.thinking += delta_think;
                        u.turns += 1;
                        if let Some(c) = cost_usd {
                            u.cost += c;
                            u.has_cost = true;
                        }
                    }
                }
                if let Some(key) = model_key {
                    let api_est = cost_usd
                        .filter(|&c| c > 0.0)
                        .unwrap_or_else(|| {
                            accounts::estimate_api_cost_usd(&key, delta_in, delta_out, delta_cache)
                        });
                    let is_free = accounts::is_free_model_label(&key);
                    let latency_ms = self
                        .turn_started_at
                        .get(&agent_id)
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    let ev = accounts::UsageEvent {
                        ts_utc: chrono::Utc::now().timestamp(),
                        model_key: key.clone(),
                        input: delta_in,
                        output: delta_out,
                        cache: delta_cache,
                        thinking: delta_think,
                        api_cost_usd: api_est,
                        is_free,
                        project: project_name,
                        latency_ms,
                        succeeded: false,
                        undone: false,
                        steered: false,
                        task_category,
                    };
                    // A CLI can report many usage deltas. Only the terminal event
                    // knows the outcome. Keep a single record per run.
                    self.pending_usage.entry(agent_id)
                        .and_modify(|total| accumulate_usage(total, &ev)).or_insert(ev);
                    let u = self.usage_per_model.entry(key).or_default();
                    u.input += delta_in;
                    u.output += delta_out;
                    u.cache += delta_cache;
                    u.thinking += delta_think;
                    u.turns += 1;
                    if let Some(c) = cost_usd {
                        u.cost += c;
                        u.has_cost = true;
                    }
                    let snap: HashMap<String, accounts::PersistedModelUsage> = self
                        .usage_per_model
                        .iter()
                        .map(|(k, t)| {
                            (
                                k.clone(),
                                accounts::PersistedModelUsage {
                                    input: t.input,
                                    output: t.output,
                                    cache: t.cache,
                                    thinking: t.thinking,
                                    cost: t.cost,
                                    has_cost: t.has_cost,
                                    turns: t.turns,
                                },
                            )
                        })
                        .collect();
                    std::thread::spawn(move || {
                        accounts::save_usage_stats(&snap);
                    });
                }
                false
    }
}

#[test]
fn usage_deltas_are_not_completed_turns() {
    let mut ev: accounts::UsageEvent = serde_json::from_value(serde_json::json!({
        "ts_utc":1,"model_key":"demo","input":10,"output":3,"cache":4,
        "api_cost_usd":0.5,"succeeded":false,"latency_ms":200
    })).unwrap();
    let mut next = ev.clone();
    next.latency_ms = 350;
    accumulate_usage(&mut ev,&next);
    assert_eq!((ev.input,ev.output,ev.cache,ev.latency_ms),(20,6,8,350));
    assert!(!ev.succeeded);
    assert_eq!(ev.api_cost_usd,1.0);
}
