//! Parser de sesiones JSONL locales de Codex CLI (`~/.codex/sessions/**/*.jsonl`).

use std::path::Path;

use orchestrator_core::AgentKind;

use super::backups::reconstruct_thread_from_turns;
use super::recovery_agy::{
    infer_working_dir_from_text, is_internal_subagent_prompt, pick_recovered_title,
    strip_cockpit_prompt_wrappers,
};
use super::types::{SavedThread, SavedTurn, SavedUsageTotals};

pub(super) fn parse_codex_transcript_thread(
    path: &Path,
    known_projects: &[String],
    default_dir: &str,
) -> Option<(String, SavedThread)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut session_id = String::new();
    let mut cwd = String::new();
    let mut turns: Vec<SavedTurn> = Vec::new();
    let mut user_count = 0usize;

    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let ty = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        if ty == "session_meta" {
            if let Some(p) = v.get("payload") {
                if let Some(id) = p
                    .get("session_id")
                    .or_else(|| p.get("id"))
                    .and_then(|x| x.as_str())
                {
                    session_id = id.to_string();
                }
                if let Some(c) = p.get("cwd").and_then(|x| x.as_str()) {
                    cwd = c.to_string();
                }
            }
        } else if ty == "response_item" {
            let Some(p) = v.get("payload") else {
                continue;
            };
            let role = p.get("role").and_then(|x| x.as_str()).unwrap_or("");
            let Some(content) = p.get("content").and_then(|x| x.as_array()) else {
                continue;
            };
            if role == "user" {
                let text: String = content
                    .iter()
                    .filter(|c| c.get("type").and_then(|x| x.as_str()) == Some("input_text"))
                    .filter_map(|c| c.get("text").and_then(|x| x.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                let cleaned = strip_cockpit_prompt_wrappers(&text);
                if cleaned.is_empty() || is_internal_subagent_prompt(&cleaned) {
                    continue;
                }
                user_count += 1;
                let id = turns.len() + 1;
                turns.push(SavedTurn {
                    id,
                    is_user: true,
                    user_text: cleaned,
                    attachments: Vec::new(),
                    markdown_text: String::new(),
                    kind: AgentKind::CodexCli,
                    model_label: "Codex".into(),
                    working_dir: cwd.clone(),
                    was_active: false,
                    thinking_text: String::new(),
                    analyzed_files: Vec::new(),
                    modified_files: Vec::new(),
                    tools: Vec::new(),
                    usage: SavedUsageTotals::default(),
                    error_text: None,
                    task_plan: None,
                    starred: false,
                });
            } else if role == "assistant" {
                let text: String = content
                    .iter()
                    .filter(|c| c.get("type").and_then(|x| x.as_str()) == Some("output_text"))
                    .filter_map(|c| c.get("text").and_then(|x| x.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(last) = turns.last_mut().filter(|t| !t.is_user) {
                    if !last.markdown_text.is_empty() {
                        last.markdown_text.push_str("\n\n");
                    }
                    last.markdown_text.push_str(trimmed);
                } else {
                    let id = turns.len() + 1;
                    turns.push(SavedTurn {
                        id,
                        is_user: false,
                        user_text: String::new(),
                        attachments: Vec::new(),
                        markdown_text: trimmed.to_string(),
                        kind: AgentKind::CodexCli,
                        model_label: "Codex".into(),
                        working_dir: cwd.clone(),
                        was_active: false,
                        thinking_text: String::new(),
                        analyzed_files: Vec::new(),
                        modified_files: Vec::new(),
                        tools: Vec::new(),
                        usage: SavedUsageTotals::default(),
                        error_text: None,
                        task_plan: None,
                        starred: false,
                    });
                }
            }
        }
    }

    if session_id.is_empty() || user_count < 2 || turns.len() < 2 {
        return None;
    }
    let working_dir = if !cwd.is_empty() && Path::new(&cwd).exists() {
        cwd
    } else {
        let sample = turns
            .iter()
            .take(4)
            .map(|t| t.user_text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        infer_working_dir_from_text(&sample, known_projects, default_dir)
    };
    for t in &mut turns {
        t.working_dir = working_dir.clone();
    }
    let synced = turns.len();
    let title = format!("[Recuperado] {}", pick_recovered_title(&turns, &session_id));
    let mut thread = reconstruct_thread_from_turns(
        orchestrator_core::AgentId::new().to_string(),
        turns,
        &working_dir,
    );
    thread.title = title;
    thread.working_dir = working_dir;
    thread.last_kind = AgentKind::CodexCli;
    thread.last_model_label = "Codex".into();
    thread.cli_sessions = [None, Some(session_id.clone()), None, None];
    thread.cli_synced_turns = [0, synced, 0, 0];
    Some((session_id, thread))
}
