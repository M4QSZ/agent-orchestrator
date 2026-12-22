//! Utilidades compartidas de recuperación de historiales y parser de transcripciones Antigravity.

use std::path::{Path, PathBuf};

use orchestrator_core::AgentKind;

use super::backups::{clean_title_snippet, reconstruct_thread_from_turns};
use super::types::{SavedThread, SavedTurn, SavedUsageTotals};

pub(super) fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub(super) fn strip_cockpit_prompt_wrappers(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if let Some(rest) = s.strip_prefix("<USER_REQUEST>") {
        s = rest.trim_start().to_string();
    }
    if s.starts_with("[Cockpit prior context")
        && let Some(cur_idx) = s.find("\n[Current request]\n")
    {
        s = s[cur_idx + "\n[Current request]\n".len()..].to_string();
    }
    for marker in [
        "</USER_REQUEST>",
        "\n[Caveman]",
        "\n[Coordinator]",
        "\n[Reglas Bridge]",
        "\n[Token-Save:",
        "\n<ADDITIONAL_METADATA>",
    ] {
        if let Some(idx) = s.find(marker) {
            s.truncate(idx);
        }
    }
    s.trim().to_string()
}

pub(super) fn is_internal_subagent_prompt(prompt: &str) -> bool {
    let t = prompt.trim();
    t.starts_with("[Subagent")
        || t.starts_with("[Edición · proyecto activo]")
        || t.starts_with("[Acceso total · proyecto activo]")
        || t.starts_with("[Lectura · proyecto activo]")
        || t.starts_with("<environment_context>")
        || t.starts_with("# AGENTS.md")
        || t.starts_with("<permissions")
        || t.starts_with("<SYSTEM_MESSAGE>")
}

pub(super) fn infer_working_dir_from_text(
    text: &str,
    known_projects: &[String],
    fallback: &str,
) -> String {
    for line in text.lines().take(12) {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Proyecto:") {
            let p = rest.trim().trim_matches('`').trim_matches('"');
            if !p.is_empty() && Path::new(p).exists() {
                return p.to_string();
            }
        }
    }
    let lower = text.to_ascii_lowercase();
    for proj in known_projects {
        let p_low = proj.to_ascii_lowercase();
        let slash_low = p_low.replace('\\', "/");
        if lower.contains(&p_low) || lower.contains(&slash_low) {
            return proj.clone();
        }
        if let Some(base) = Path::new(proj).file_name().and_then(|n| n.to_str()) {
            let bl = base.to_ascii_lowercase();
            if bl.len() >= 4
                && (lower.contains(&format!("\\{bl}")) || lower.contains(&format!("/{bl}")))
            {
                return proj.clone();
            }
        }
    }
    fallback.to_string()
}

pub(super) fn pick_recovered_title(turns: &[SavedTurn], fallback: &str) -> String {
    let best = turns
        .iter()
        .filter(|t| t.is_user && !t.user_text.trim().is_empty())
        .find(|t| {
            let u = t.user_text.trim();
            !u.starts_with("GOAL:") && !u.starts_with("[Cockpit prior context")
        })
        .or_else(|| {
            turns
                .iter()
                .rev()
                .find(|t| t.is_user && !t.user_text.trim().is_empty())
        });
    match best {
        Some(t) => clean_title_snippet(&t.user_text, 54),
        None => fallback.to_string(),
    }
}

/// Auto-hidrata los turnos de un hilo existente desde su `transcript.jsonl` nativo de Antigravity
/// cuando tanto `sessions/<id>.jsonl` como `sessions/<id>.jsonl.bak` quedaron vacíos o dañados.
pub(super) fn hydrate_turns_from_agy_conv_in(
    home_dir: Option<&Path>,
    conv_id: &str,
    working_dir: &str,
) -> Option<Vec<SavedTurn>> {
    let home = home_dir?;
    let logs = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("brain")
        .join(conv_id)
        .join(".system_generated")
        .join("logs");
    let full = logs.join("transcript_full.jsonl");
    let tr = if full.is_file() {
        full
    } else {
        logs.join("transcript.jsonl")
    };
    if !tr.is_file() {
        return None;
    }
    let (turns, _) = parse_agy_transcript_turns(&tr, working_dir, 1)?;
    Some(turns)
}

pub(super) fn parse_agy_transcript_turns(
    path: &Path,
    default_dir: &str,
    min_user_turns: usize,
) -> Option<(Vec<SavedTurn>, String)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut turns: Vec<SavedTurn> = Vec::new();
    let mut user_count = 0usize;
    let mut last_model = String::from("Antigravity");
    let mut cur_asst_md = String::new();
    let mut cur_asst_think = String::new();
    let mut cur_usage = SavedUsageTotals::default();

    let flush_asst = |turns: &mut Vec<SavedTurn>,
                      md: &mut String,
                      think: &mut String,
                      usage: &mut SavedUsageTotals,
                      model: &str,
                      wdir: &str| {
        if !md.trim().is_empty() || !think.trim().is_empty() {
            let id = turns.len() + 1;
            turns.push(SavedTurn {
                id,
                is_user: false,
                user_text: String::new(),
                attachments: Vec::new(),
                markdown_text: std::mem::take(md),
                kind: AgentKind::Antigravity,
                model_label: model.to_string(),
                working_dir: wdir.to_string(),
                was_active: false,
                thinking_text: std::mem::take(think),
                analyzed_files: Vec::new(),
                modified_files: Vec::new(),
                tools: Vec::new(),
                usage: std::mem::take(usage),
                error_text: None,
                task_plan: None,
                starred: false,
            });
        }
    };

    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let ty = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let src = v.get("source").and_then(|x| x.as_str()).unwrap_or("");
        if ty == "USER_INPUT" && src == "USER_EXPLICIT" {
            let content = v.get("content").and_then(|x| x.as_str()).unwrap_or("");
            let cleaned = strip_cockpit_prompt_wrappers(content);
            if cleaned.is_empty() {
                continue;
            }
            if user_count == 0 && is_internal_subagent_prompt(&cleaned) {
                return None;
            }
            flush_asst(
                &mut turns,
                &mut cur_asst_md,
                &mut cur_asst_think,
                &mut cur_usage,
                &last_model,
                default_dir,
            );
            user_count += 1;
            let id = turns.len() + 1;
            turns.push(SavedTurn {
                id,
                is_user: true,
                user_text: cleaned,
                attachments: Vec::new(),
                markdown_text: String::new(),
                kind: AgentKind::Antigravity,
                model_label: last_model.clone(),
                working_dir: default_dir.to_string(),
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
        } else if ty == "PLANNER_RESPONSE" {
            if let Some(m) = v.get("model").and_then(|x| x.as_str()) {
                if !m.is_empty() {
                    last_model = m.to_string();
                }
            }
            if let Some(t) = v.get("thinking").and_then(|x| x.as_str()) {
                if !t.is_empty() {
                    if !cur_asst_think.is_empty() {
                        cur_asst_think.push('\n');
                    }
                    cur_asst_think.push_str(t);
                }
            }
            if let Some(c) = v.get("content").and_then(|x| x.as_str()) {
                let cleaned = orchestrator_core::agent::strip_system_message_blocks(c);
                if !cleaned.trim().is_empty() {
                    if !cur_asst_md.is_empty() {
                        cur_asst_md.push_str("\n\n");
                    }
                    cur_asst_md.push_str(cleaned.trim());
                }
            }
            cur_usage.input = cur_usage
                .input
                .saturating_add(v.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0));
            cur_usage.output = cur_usage
                .output
                .saturating_add(v.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0));
            cur_usage.cache = cur_usage.cache.saturating_add(
                v.get("cache_read_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
            );
            cur_usage.turns = cur_usage.turns.saturating_add(1);
        }
    }
    flush_asst(
        &mut turns,
        &mut cur_asst_md,
        &mut cur_asst_think,
        &mut cur_usage,
        &last_model,
        default_dir,
    );

    if user_count < min_user_turns || turns.len() < min_user_turns {
        return None;
    }
    Some((turns, last_model))
}

pub(super) fn parse_agy_transcript_thread(
    conv_id: &str,
    path: &Path,
    known_projects: &[String],
    default_dir: &str,
) -> Option<SavedThread> {
    let (mut turns, last_model) = parse_agy_transcript_turns(path, default_dir, 2)?;
    let mut all_sample_text = String::new();
    for t in &turns {
        if all_sample_text.len() >= 4096 {
            break;
        }
        let sample = if t.is_user { &t.user_text } else { &t.markdown_text };
        if !sample.is_empty() {
            let cut = sample
                .char_indices()
                .take(512)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0);
            all_sample_text.push_str(&sample[..cut]);
            all_sample_text.push('\n');
        }
    }

    let working_dir = infer_working_dir_from_text(&all_sample_text, known_projects, default_dir);
    for t in &mut turns {
        t.working_dir = working_dir.clone();
    }
    let synced = turns.len();
    let title = format!("[Recuperado] {}", pick_recovered_title(&turns, conv_id));
    let mut thread = reconstruct_thread_from_turns(
        orchestrator_core::AgentId::new().to_string(),
        turns,
        &working_dir,
    );
    thread.title = title;
    thread.working_dir = working_dir;
    thread.last_kind = AgentKind::Antigravity;
    thread.last_model_label = last_model;
    thread.cli_sessions = [None, None, Some(conv_id.to_string()), None];
    thread.cli_synced_turns = [0, 0, synced, 0];
    Some(thread)
}
