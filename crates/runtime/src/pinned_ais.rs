//! Persistent store for up to 4 user-pinned favorite AI models (`pinned-ais.json`).

use std::path::{Path, PathBuf};

use orchestrator_core::AgentKind;

pub const FAVORITE_AI_PIN_LIMIT: usize = 4;
const AUTO_MODEL_SENTINEL: &str = "__auto__";

/// Canonical engine prefix used in `"<kind_key>::<model_id>"` keys.
pub fn kind_key(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => "claude",
        AgentKind::CodexCli => "codex",
        AgentKind::Antigravity => "agy",
        AgentKind::OpenCode => "opencode",
    }
}

/// Parses a provider prefix into an `AgentKind`.
pub fn parse_kind_key(raw: &str) -> Option<AgentKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude_code" | "claudecode" => Some(AgentKind::ClaudeCode),
        "codex" | "codex_cli" | "codexcli" => Some(AgentKind::CodexCli),
        "agy" | "antigravity" => Some(AgentKind::Antigravity),
        "opencode" | "open_code" => Some(AgentKind::OpenCode),
        _ => None,
    }
}

/// Formats `(kind, model_id)` cleanly as `"<kind_key>::<model_id>"`.
/// Empty `model_id` (an engine's Auto entry) is encoded as `"<kind_key>::__auto__"`.
pub fn format_key(kind: AgentKind, model_id: &str) -> String {
    let trimmed = model_id.trim();
    let id_part = if trimmed.is_empty() {
        AUTO_MODEL_SENTINEL
    } else {
        trimmed
    };
    format!("{}::{id_part}", kind_key(kind))
}

/// Parses and validates a `"<kind_key>::<model_id>"` pin key.
/// Rejects empty strings, unknown providers, empty model IDs (`"claude::"`), or control characters.
pub fn parse_key(raw: &str) -> Option<(AgentKind, String)> {
    let (k_raw, id_raw) = raw.split_once("::")?;
    let kind = parse_kind_key(k_raw)?;
    let id = id_raw.trim();
    if id.is_empty() || id.chars().any(|c| c.is_control()) {
        return None;
    }
    let resolved_id = if id == AUTO_MODEL_SENTINEL {
        String::new()
    } else {
        id.to_owned()
    };
    Some((kind, resolved_id))
}

/// Returns the canonical `"<kind_key>::<model_id>"` representation if valid.
pub fn canonical_key(raw: &str) -> Option<String> {
    let (kind, id) = parse_key(raw)?;
    Some(format_key(kind, &id))
}

fn normalized(keys: Vec<String>) -> Vec<String> {
    let mut pins: Vec<String> = Vec::new();
    for raw in keys {
        let Some(canon) = canonical_key(&raw) else {
            continue;
        };
        if !pins
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&canon))
        {
            pins.push(canon);
        }
        if pins.len() == FAVORITE_AI_PIN_LIMIT {
            break;
        }
    }
    pins
}

pub fn pin_path() -> PathBuf {
    crate::skills::app_data_dir().join("pinned-ais.json")
}

pub fn read_at(path: &Path) -> Result<Vec<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<Vec<String>>(&bytes)
            .map(normalized)
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn load() -> Vec<String> {
    read_at(&pin_path()).unwrap_or_default()
}

/// Atomically toggles `key` in `path`.
/// Returns `Ok((updated_pins, true))` when pinned, `Ok((updated_pins, false))` when unpinned,
/// or `Err("4/4")` when already at `FAVORITE_AI_PIN_LIMIT` (never evicting an existing pin).
pub fn toggle_at(path: &Path, key: &str) -> Result<(Vec<String>, bool), String> {
    let canon = canonical_key(key).ok_or_else(|| "Unknown or invalid AI model key".to_string())?;
    let mut pins = read_at(path)?;
    let now_pinned = if let Some(ix) = pins
        .iter()
        .position(|item| item.eq_ignore_ascii_case(&canon))
    {
        pins.remove(ix);
        false
    } else if pins.len() < FAVORITE_AI_PIN_LIMIT {
        pins.push(canon);
        true
    } else {
        return Err("4/4".into());
    };
    let bytes = serde_json::to_vec(&pins).map_err(|e| e.to_string())?;
    crate::workspace_state::atomic_write_bytes(path, &bytes)?;
    Ok((pins, now_pinned))
}

pub fn toggle(key: &str) -> Result<(Vec<String>, bool), String> {
    toggle_at(&pin_path(), key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_pin_file(tag: &str) -> (PathBuf, PathBuf) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cockpit-pinned-ais-{tag}-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pinned-ais.json");
        (dir, path)
    }

    #[test]
    fn pins_persist_deduplicate_and_fifth_never_evicts() {
        let (dir, path) = temp_pin_file("persist-limit");
        // Seed with invalid, empty, unknown, and duplicate entries.
        std::fs::write(
            &path,
            br#"["","unknown::foo","claude::","claude::claude-opus-5-5","CLAUDE::claude-opus-5-5","codex::gpt-6.2-sol"]"#,
        )
        .unwrap();

        assert_eq!(
            read_at(&path).unwrap(),
            vec![
                "claude::claude-opus-5-5".to_string(),
                "codex::gpt-6.2-sol".to_string()
            ]
        );

        let (pins3, pinned3) = toggle_at(&path, "agy::gemini-4-neon").unwrap();
        assert!(pinned3);
        assert_eq!(pins3.len(), 3);

        let (pins4, pinned4) =
            toggle_at(&path, "opencode::opencode/deepseek-v4.1-flash-free").unwrap();
        assert!(pinned4);
        assert_eq!(pins4.len(), FAVORITE_AI_PIN_LIMIT);

        // 5th pin must fail with "4/4" and never evict existing pins.
        let fifth = toggle_at(&path, "claude::claude-sonnet-5-5");
        assert_eq!(fifth.unwrap_err(), "4/4");
        assert_eq!(
            read_at(&path).unwrap(),
            vec![
                "claude::claude-opus-5-5",
                "codex::gpt-6.2-sol",
                "agy::gemini-4-neon",
                "opencode::opencode/deepseek-v4.1-flash-free",
            ]
        );

        // Unpin one and re-pin a different favorite AI.
        let (after_unpin, is_pinned) = toggle_at(&path, "codex::gpt-6.2-sol").unwrap();
        assert!(!is_pinned);
        assert_eq!(after_unpin.len(), 3);

        let (after_repin, is_pinned_again) = toggle_at(&path, "claude::claude-sonnet-5-5").unwrap();
        assert!(is_pinned_again);
        assert_eq!(
            after_repin,
            vec![
                "claude::claude-opus-5-5",
                "agy::gemini-4-neon",
                "opencode::opencode/deepseek-v4.1-flash-free",
                "claude::claude-sonnet-5-5",
            ]
        );

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn rejects_unknown_empty_and_control_char_keys() {
        let (dir, path) = temp_pin_file("reject-bad");
        for bad in [
            "",
            "   ",
            "claude",
            "claude::",
            "claude::   ",
            "bogus::gpt-5",
            "codex::gpt\n5",
            "agy::model\0id",
        ] {
            assert!(parse_key(bad).is_none(), "expected reject for {bad:?}");
            assert!(
                toggle_at(&path, bad).is_err(),
                "expected toggle_at error for {bad:?}"
            );
        }
        // Auto sentinel round-trips cleanly via format_key / parse_key.
        let auto_key = format_key(AgentKind::ClaudeCode, "");
        assert_eq!(auto_key, "claude::__auto__");
        assert_eq!(parse_key(&auto_key), Some((AgentKind::ClaudeCode, String::new())));

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn corrupted_json_is_never_overwritten_and_errors_safely() {
        let (dir, path) = temp_pin_file("corrupt");
        std::fs::write(&path, b"{not valid json").unwrap();

        assert!(read_at(&path).is_err());
        assert!(toggle_at(&path, "claude::claude-opus-5-5").is_err());
        // Original bytes remain intact so user data isn't silently clobbered.
        assert_eq!(std::fs::read(&path).unwrap(), b"{not valid json");

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }
}
