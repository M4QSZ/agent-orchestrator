//! Discovers existing local conversations from Claude Code, Codex CLI, and Antigravity
//! so the user can import and continue active threads directly inside the unified cockpit.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use orchestrator_core::AgentKind;

#[derive(Debug, Clone)]
pub struct ImportedTurn {
    pub is_user: bool,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ImportedConversation {
    pub kind: AgentKind,
    pub session_id: String,
    pub title: String,
    pub working_dir: Option<PathBuf>,
    pub updated_epoch: i64,
    pub turns: Vec<ImportedTurn>,
}

fn file_mtime_epoch(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn collect_files_recursive(dir: &Path, ext: &str, out: &mut Vec<(i64, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "subagents") {
                continue;
            }
            collect_files_recursive(&p, ext, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push((file_mtime_epoch(&p), p));
        }
    }
}

fn clean_title(raw: &str, fallback: &str) -> String {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('<'))
        .unwrap_or(fallback);
    let mut s: String = first_line.chars().take(64).collect();
    if first_line.chars().count() > 64 {
        s.push('…');
    }
    if s.trim().is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

fn extract_content_text(val: &serde_json::Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    if let Some(arr) = val.as_array() {
        let parts: Vec<&str> = arr
            .iter()
            .filter_map(|item| {
                let kind = item.get("type").and_then(|t| t.as_str()).unwrap_or("text");
                if kind == "text" || kind == "input_text" || kind == "output_text" {
                    item.get("text").and_then(|t| t.as_str())
                } else {
                    None
                }
            })
            .collect();
        return parts.join("\n");
    }
    String::new()
}

fn push_capped_turn(turns: &mut Vec<ImportedTurn>, is_user: bool, raw: String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    // Skip Codex/Claude/Cockpit boilerplate blocks to avoid re-injecting noise into imported history.
    if is_user
        && (trimmed.starts_with("<environment_context")
            || trimmed.starts_with("<permissions")
            || trimmed.starts_with("<collaboration_mode")
            || trimmed.starts_with("<system-reminder")
            || trimmed.starts_with("# AGENTS.md")
            || trimmed.starts_with("[Historial previo de Cockpit")
            || trimmed.starts_with("[Cockpit prior context")
            || trimmed.starts_with("[Ahorro tokens:")
            || trimmed.starts_with("[Token-Save:")
            || trimmed.starts_with("[Coordinador]")
            || trimmed.starts_with("[Coordinator]")
            || trimmed.starts_with("[Adjuntos de este turno:"))
    {
        return;
    }
    let text: String = trimmed.chars().take(4_000).collect();
    if let Some(last) = turns.last_mut()
        && last.is_user == is_user
        && !is_user
    {
        if !last.text.is_empty() {
            last.text.push_str("\n\n");
        }
        last.text.push_str(&text);
    } else {
        turns.push(ImportedTurn { is_user, text });
    }
    if turns.len() > 30 {
        turns.drain(..turns.len() - 30);
    }
}

fn parse_claude_file(path: &Path, mtime: i64) -> Option<ImportedConversation> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let mut session_id = stem.clone();
    let mut cwd: Option<PathBuf> = None;
    let mut turns = Vec::new();
    let mut first_user: Option<String> = None;

    for line in reader.lines().map_while(Result::ok) {
        if line.len() > 200_000 || !line.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(sid) = v.get("sessionId").and_then(|s| s.as_str())
            && !sid.is_empty()
        {
            session_id = sid.to_string();
        }
        if cwd.is_none()
            && let Some(c) = v.get("cwd").and_then(|s| s.as_str())
            && !c.is_empty()
        {
            cwd = Some(PathBuf::from(c));
        }
        match v.get("type").and_then(|t| t.as_str()) {
            Some("user") => {
                if v.get("isMeta").and_then(|m| m.as_bool()).unwrap_or(false) {
                    continue;
                }
                if let Some(content) = v.get("message").and_then(|m| m.get("content")) {
                    let txt = extract_content_text(content);
                    if !txt.trim().is_empty() && !txt.trim_start().starts_with("<local-command") {
                        if first_user.is_none() {
                            first_user = Some(txt.clone());
                        }
                        push_capped_turn(&mut turns, true, txt);
                    }
                }
            }
            Some("assistant") => {
                if let Some(content) = v.get("message").and_then(|m| m.get("content")) {
                    let txt = extract_content_text(content);
                    if !txt.trim().is_empty() && !txt.contains("API Error: 403") {
                        push_capped_turn(&mut turns, false, txt);
                    }
                }
            }
            _ => {}
        }
    }

    let first = first_user?;
    Some(ImportedConversation {
        kind: AgentKind::ClaudeCode,
        session_id,
        title: clean_title(&first, "Claude session"),
        working_dir: cwd,
        updated_epoch: mtime,
        turns,
    })
}

fn load_codex_titles(home: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(file) = File::open(home.join(".codex").join("session_index.jsonl")) else {
        return map;
    };
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line)
            && let (Some(id), Some(name)) = (
                v.get("id").and_then(|s| s.as_str()),
                v.get("thread_name").and_then(|s| s.as_str()),
            )
            && !name.trim().is_empty()
        {
            map.insert(id.to_string(), name.trim().to_string());
        }
    }
    map
}

fn parse_codex_file(
    path: &Path,
    mtime: i64,
    titles: &HashMap<String, String>,
) -> Option<ImportedConversation> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut session_id: Option<String> = None;
    let mut cwd: Option<PathBuf> = None;
    let mut turns = Vec::new();
    let mut first_user: Option<String> = None;

    for line in reader.lines().map_while(Result::ok) {
        if line.len() > 250_000 || !line.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let top_type = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let payload = v.get("payload").unwrap_or(&v);
        match top_type {
            "session_meta" => {
                if let Some(id) = payload.get("id").and_then(|s| s.as_str()) {
                    session_id = Some(id.to_string());
                }
                if cwd.is_none()
                    && let Some(c) = payload.get("cwd").and_then(|s| s.as_str())
                {
                    cwd = Some(PathBuf::from(c));
                }
            }
            "response_item"
                if payload.get("type").and_then(|t| t.as_str()) == Some("message") =>
            {
                let role = payload.get("role").and_then(|r| r.as_str()).unwrap_or("");
                if role == "user" || role == "assistant" {
                    let is_user = role == "user";
                    if let Some(c) = payload.get("content") {
                        let txt = extract_content_text(c);
                        let before_len = turns.len();
                        push_capped_turn(&mut turns, is_user, txt.clone());
                        if is_user && turns.len() > before_len && first_user.is_none() {
                            first_user = Some(txt);
                        }
                    }
                }
            }
            "event_msg" => {
                let pt = payload.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if pt == "user_message"
                    && let Some(msg) = payload.get("message").and_then(|s| s.as_str())
                    && first_user.is_none()
                {
                    first_user = Some(msg.to_string());
                    if turns.is_empty() {
                        push_capped_turn(&mut turns, true, msg.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    let id = session_id?;
    if turns.is_empty() && !titles.contains_key(&id) {
        return None;
    }
    let title = titles
        .get(&id)
        .cloned()
        .or_else(|| first_user.as_deref().map(|u| clean_title(u, "Codex session")))
        .unwrap_or_else(|| format!("Codex · {}", &id.chars().take(8).collect::<String>()));

    Some(ImportedConversation {
        kind: AgentKind::CodexCli,
        session_id: id,
        title,
        working_dir: cwd,
        updated_epoch: mtime,
        turns,
    })
}

fn extract_agy_title(home: &Path, id: &str) -> String {
    let pb = home
        .join(".gemini")
        .join("antigravity")
        .join("chapter_titles")
        .join(format!("{id}.pb"));
    if let Ok(bytes) = std::fs::read(&pb) {
        let mut best = String::new();
        let mut cur = String::new();
        let text = String::from_utf8_lossy(&bytes);
        for ch in text.chars() {
            if ch.is_alphanumeric() || " .,_-:/?!áéíóúÁÉÍÓÚñÑ()".contains(ch) {
                cur.push(ch);
            } else {
                if cur.trim().len() >= 10 && cur.contains(' ') {
                    best = cur.trim().to_string();
                }
                cur.clear();
            }
        }
        if cur.trim().len() >= 10 && cur.contains(' ') {
            best = cur.trim().to_string();
        }
        if !best.is_empty() {
            return clean_title(&best, "Antigravity session");
        }
    }
    format!("Antigravity · {}", &id.chars().take(8).collect::<String>())
}

pub fn list_recent_conversations(limit_per_kind: usize) -> Vec<ImportedConversation> {
    let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();

    // 1. Claude Code
    let mut claude_files = Vec::new();
    collect_files_recursive(&home.join(".claude").join("projects"), "jsonl", &mut claude_files);
    claude_files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut count = 0;
    for (mtime, path) in claude_files {
        if count >= limit_per_kind {
            break;
        }
        if let Some(conv) = parse_claude_file(&path, mtime) {
            out.push(conv);
            count += 1;
        }
    }

    // 2. Codex CLI
    let codex_titles = load_codex_titles(&home);
    let mut codex_files = Vec::new();
    collect_files_recursive(&home.join(".codex").join("sessions"), "jsonl", &mut codex_files);
    codex_files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut count = 0;
    for (mtime, path) in codex_files {
        if count >= limit_per_kind {
            break;
        }
        if let Some(conv) = parse_codex_file(&path, mtime, &codex_titles) {
            out.push(conv);
            count += 1;
        }
    }

    // 3. Antigravity
    let mut agy_files = Vec::new();
    collect_files_recursive(
        &home.join(".gemini").join("antigravity").join("conversations"),
        "db",
        &mut agy_files,
    );
    agy_files.sort_by(|a, b| b.0.cmp(&a.0));
    for (mtime, path) in agy_files.into_iter().take(limit_per_kind) {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            out.push(ImportedConversation {
                kind: AgentKind::Antigravity,
                session_id: stem.to_string(),
                title: extract_agy_title(&home, stem),
                working_dir: None,
                updated_epoch: mtime,
                turns: Vec::new(),
            });
        }
    }

    out.sort_by(|a, b| b.updated_epoch.cmp(&a.updated_epoch));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_and_codex_history_files() {
        let dir = std::env::temp_dir().join(format!("histtest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let claude_p = dir.join("sess-a.jsonl");
        std::fs::write(
            &claude_p,
            "{\"type\":\"user\",\"sessionId\":\"sess-a\",\"cwd\":\"C:/repo\",\"message\":{\"role\":\"user\",\"content\":\"Build inventory\"}}\n\
             {\"type\":\"assistant\",\"sessionId\":\"sess-a\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Sure thing.\"}]}}\n",
        )
        .unwrap();
        let c = parse_claude_file(&claude_p, 100).unwrap();
        assert_eq!(c.title, "Build inventory");
        assert_eq!(c.turns.len(), 2);

        let codex_p = dir.join("rollout.jsonl");
        std::fs::write(
            &codex_p,
            "{\"type\":\"session_meta\",\"payload\":{\"id\":\"th-42\",\"cwd\":\"C:/app\"}}\n\
             {\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"Check DB\"}]}}\n\
             {\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"Done\"}]}}\n",
        )
        .unwrap();
        let mut map = HashMap::new();
        map.insert("th-42".into(), "Database Audit".into());
        let x = parse_codex_file(&codex_p, 200, &map).unwrap();
        assert_eq!(x.title, "Database Audit");
        assert_eq!(x.turns.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
