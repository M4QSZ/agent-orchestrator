//! Normalización de firmas de error, hashes FNV-1a y similitud de scripts para `LoopGuard`.

use std::collections::HashSet;

pub(super) fn is_queue_poll_only_action(tool: &str, normalized_args: &str) -> bool {
    if matches!(tool, "cockpit_resources" | "cockpit_terminal_status") {
        return true;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(normalized_args) else {
        return false;
    };
    let action = v
        .get("action")
        .and_then(|a| a.as_str())
        .map(|s| s.trim().to_ascii_lowercase());
    if tool == "pc_run_command_queued" {
        return matches!(action.as_deref(), Some("status" | "list" | "wait" | "cancel"));
    }
    if tool == "cockpit_tasks" {
        let is_bg_id = v
            .get("id")
            .and_then(|s| s.as_str())
            .is_some_and(|s| s.trim().starts_with("bg-"))
            || v.get("ids").and_then(|a| a.as_array()).is_some();
        return is_bg_id
            || matches!(
                action.as_deref(),
                Some("delegate_status" | "delegates" | "delegate" | "get")
            );
    }
    false
}

pub(super) fn is_async_queue_or_poll_call(tool: &str, normalized_args: &str) -> bool {
    tool == "pc_run_command_queued" || is_queue_poll_only_action(tool, normalized_args)
}

pub(super) fn extract_test_command_signature(tool: &str, normalized_args: &str) -> Option<u64> {
    if tool == "cockpit_rts" {
        return Some(fnv1a64(format!("rts:{normalized_args}").as_bytes()));
    }
    if tool == "pc_run_command_queued" {
        let v: serde_json::Value = serde_json::from_str(normalized_args).ok()?;
        let action = v
            .get("action")
            .and_then(|a| a.as_str())
            .map(|s| s.trim().to_ascii_lowercase());
        if matches!(action.as_deref(), Some("status" | "list" | "wait" | "cancel")) {
            return None;
        }
        let cmd = v.get("command")?.as_str()?.trim().to_ascii_lowercase();
        let is_test = cmd.contains("cargo test")
            || cmd.contains("cargo check")
            || cmd.contains("pytest")
            || cmd.contains("npm test")
            || cmd.contains("vitest")
            || cmd.contains("jest");
        if is_test {
            return Some(fnv1a64(cmd.as_bytes()));
        }
    }
    None
}

pub(super) fn tokenize_code_words(src: &str) -> HashSet<String> {
    src.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.len() >= 3)
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

pub(super) fn jaccard_similarity(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count().max(1) as f64;
    inter / union
}

pub(super) fn extract_read_path(normalized_args: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(normalized_args).ok()?;
    let raw = v.get("path")?.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    Some(raw.replace('\\', "/").to_ascii_lowercase())
}

pub(super) fn extract_failed_hunk(normalized_args: &str) -> Option<String> {
    let raw = serde_json::from_str::<serde_json::Value>(normalized_args)
        .ok()
        .and_then(|v| {
            v.get("target")
                .and_then(|t| t.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    v.get("edits")
                        .and_then(|e| e.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|first| first.get("target"))
                        .and_then(|t| t.as_str())
                        .map(str::to_string)
                })
        })
        .unwrap_or_else(|| normalized_args.to_string());
    let compact: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(110)
        .collect();
    (!compact.is_empty()).then_some(compact)
}

/// Normaliza números de línea/columna y direcciones hexadecimales antes de aplicar hash a `stderr`
/// para detectar el mismo error de compilación aunque se desplace de línea.
pub fn normalize_error_signature(stderr: &str) -> String {
    let mut out = String::with_capacity(stderr.len().min(512));
    let mut chars = stderr.trim().chars().peekable();
    let mut prev_space = false;
    while let Some(c) = chars.next() {
        if out.len() >= 400 {
            break;
        }
        if c == '0' && matches!(chars.peek(), Some('x' | 'X')) {
            chars.next();
            while chars.peek().is_some_and(|ch| ch.is_ascii_hexdigit()) {
                chars.next();
            }
            out.push_str("0x#");
            prev_space = false;
            continue;
        }
        if c.is_ascii_digit() {
            let after_error_code = out.ends_with('E') || out.ends_with("TS");
            if after_error_code {
                out.push(c);
                while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    if let Some(d) = chars.next() {
                        out.push(d);
                    }
                }
            } else {
                while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    chars.next();
                }
                if !out.ends_with('#') {
                    out.push('#');
                }
            }
            prev_space = false;
            continue;
        }
        if c.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out
}

pub(super) fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
