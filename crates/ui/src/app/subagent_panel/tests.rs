use super::*;
use orchestrator_runtime::coordination::ActiveSession;

fn mock_session(run_id: &str, thread_id: ThreadId) -> ActiveSession {
    ActiveSession {
        run_id: run_id.to_string(),
        thread_id: thread_id.to_string(),
        parent_run: None,
        pid: 1,
        engine: "Codex".to_string(),
        model: "gpt-5".to_string(),
        working_dir: PathBuf::from("."),
        title: "Task".to_string(),
        status: "Trabajando".to_string(),
        active_files: Vec::new(),
        modified_files: Vec::new(),
        activity: Vec::new(),
        input_tokens: 0,
        output_tokens: 0,
        result_preview: None,
        prompt_text: String::new(),
        thinking_text: String::new(),
        response_text: String::new(),
        started_at: 100,
        heartbeat_at: 105,
    }
}

#[test]
fn compact_subagent_model_label_matches_chat_style() {
    assert_eq!(
        compact_subagent_model_label(AgentKind::Antigravity, "gemini-4-neon-medium"),
        "Neon Med"
    );
    assert_eq!(
        compact_subagent_model_label(AgentKind::Antigravity, "gemini-4-neon-high"),
        "Neon High"
    );
    assert_eq!(
        compact_subagent_model_label(AgentKind::Antigravity, "gemini-4-neon-xhigh"),
        "Neon XHigh"
    );
    assert_eq!(
        compact_subagent_model_label(AgentKind::Antigravity, "gemini-3.8-flash"),
        "3.8 Flash"
    );
    assert_eq!(
        compact_subagent_model_label(AgentKind::ClaudeCode, "claude-sonnet-5-5"),
        "Sonnet 5.5"
    );
    assert_eq!(
        compact_subagent_model_label(AgentKind::CodexCli, "gpt-6.2-sol"),
        "6.2 Sol"
    );
}

#[test]
fn switching_to_chat_without_subagents_closes_subagent_panel() {
    let chat_a = ThreadId::new();
    let chat_b = ThreadId::new();
    let mut cache = HashMap::new();
    cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
    let mut saved = HashMap::new();

    let (view, open) = resolve_subagent_panel_switch(
        Some(chat_a),
        Some(chat_b),
        true,
        false,
        true,
        false,
        Some("run-a"),
        &mut saved,
        &cache,
    );
    assert_eq!(view, None);
    assert!(!open);
    assert_eq!(saved.get(&chat_a).map(String::as_str), Some("run-a"));

    // Returning to chat_a restores its subagent panel.
    let (view_back, open_back) = resolve_subagent_panel_switch(
        Some(chat_b),
        Some(chat_a),
        true,
        false,
        open,
        false,
        view.as_deref(),
        &mut saved,
        &cache,
    );
    assert_eq!(view_back.as_deref(), Some("run-a"));
    assert!(open_back);
}

#[test]
fn switching_between_chats_shows_each_chats_own_subagent() {
    let chat_a = ThreadId::new();
    let chat_b = ThreadId::new();
    let mut cache = HashMap::new();
    cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
    cache.insert("run-b".to_string(), mock_session("run-b", chat_b));
    let mut saved = HashMap::new();
    saved.insert(chat_b, "run-b".to_string());

    let (view, open) = resolve_subagent_panel_switch(
        Some(chat_a),
        Some(chat_b),
        true,
        false,
        true,
        false,
        Some("run-a"),
        &mut saved,
        &cache,
    );
    assert_eq!(view.as_deref(), Some("run-b"));
    assert!(open);
    assert_eq!(saved.get(&chat_a).map(String::as_str), Some("run-a"));
}

#[test]
fn switching_never_closes_other_right_panels_or_leaks_across_hub() {
    let chat_a = ThreadId::new();
    let chat_b = ThreadId::new();
    let mut cache = HashMap::new();
    cache.insert("run-a".to_string(), mock_session("run-a", chat_a));
    let mut saved = HashMap::new();
    saved.insert(chat_a, "run-a".to_string());

    // Other panel open (e.g. terminal/changes) stays open and is not replaced by subagent.
    let (view, open) = resolve_subagent_panel_switch(
        Some(chat_b),
        Some(chat_a),
        true,
        false,
        true,
        true,
        None,
        &mut saved,
        &cache,
    );
    assert_eq!(view, None);
    assert!(open);

    // Project hub never displays a chat's subagent panel.
    let (hub_view, hub_open) = resolve_subagent_panel_switch(
        Some(chat_a),
        Some(chat_a),
        true,
        true,
        true,
        false,
        Some("run-a"),
        &mut saved,
        &cache,
    );
    assert_eq!(hub_view, None);
    assert!(!hub_open);
}
