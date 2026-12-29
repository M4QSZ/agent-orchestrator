//! Motor nativo de orquestación cross-chat persistente (`Chat Relay` A <-> B) y lectura/envío de chats.

pub mod chats;
pub mod engine;
pub mod store;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub const DEFAULT_STOP_PHRASES: &[&str] = &["RELAY_DONE", "STOP_LOOP", "BLOCKED"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayState {
    Running,
    Paused,
    Completed,
    Failed,
    Stopped,
}

impl RelayState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "running" => Self::Running,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::Stopped,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Running | Self::Paused)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelayLeg {
    A,
    B,
}

impl RelayLeg {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }

    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("B") {
            Self::B
        } else {
            Self::A
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OnCrashPolicy {
    #[default]
    RetryOnce,
    Pause,
}

impl OnCrashPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RetryOnce => "retry_once",
            Self::Pause => "pause",
        }
    }

    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("pause") {
            Self::Pause
        } else {
            Self::RetryOnce
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRelay {
    pub id: String,
    pub name: String,
    pub state: RelayState,
    pub thread_a: String,
    pub thread_b: String,
    pub current_leg: RelayLeg,
    pub round: u32,
    pub max_rounds: u32,
    pub initial_prompt_a: String,
    pub template_to_a: String,
    pub template_to_b: String,
    pub extract_fenced_tag: Option<String>,
    pub last_processed_turn_a: Option<String>,
    pub last_processed_turn_b: Option<String>,
    pub stop_phrases: Vec<String>,
    pub max_turn_secs: u64,
    pub cooldown_secs: u64,
    pub max_consecutive_errors: u32,
    pub consecutive_errors: u32,
    pub on_crash: OnCrashPolicy,
    pub notify_thread_id: Option<String>,
    pub last_error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl ChatRelay {
    pub fn expected_thread(&self) -> &str {
        match self.current_leg {
            RelayLeg::A => &self.thread_a,
            RelayLeg::B => &self.thread_b,
        }
    }

    pub fn opposite_thread(&self) -> &str {
        match self.current_leg {
            RelayLeg::A => &self.thread_b,
            RelayLeg::B => &self.thread_a,
        }
    }

    pub fn last_processed_for(&self, leg: RelayLeg) -> Option<&str> {
        match leg {
            RelayLeg::A => self.last_processed_turn_a.as_deref(),
            RelayLeg::B => self.last_processed_turn_b.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRelayEvent {
    pub id: i64,
    pub relay_id: String,
    pub round: u32,
    pub from_thread: String,
    pub to_thread: String,
    pub source_turn_id: String,
    pub output_hash: String,
    pub status: String,
    pub summary: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct CreateRelaySpec {
    pub name: Option<String>,
    pub thread_a: String,
    pub thread_b: String,
    pub initial_prompt_a: String,
    pub max_rounds: u32,
    pub template_to_a: Option<String>,
    pub template_to_b: Option<String>,
    pub extract_fenced_tag: Option<String>,
    pub stop_phrases: Option<Vec<String>>,
    pub max_turn_secs: Option<u64>,
    pub cooldown_secs: Option<u64>,
    pub max_consecutive_errors: Option<u32>,
    pub on_crash: Option<OnCrashPolicy>,
    pub notify_thread_id: Option<String>,
}

/// Resultado de un turno finalizado para el motor de relay.
#[derive(Debug, Clone)]
pub struct RelayTurnOutcome {
    pub thread_id: String,
    pub turn_id: String,
    pub assistant_text: String,
    pub is_error: bool,
    pub error_text: Option<String>,
    pub awaiting_approval: bool,
}

/// Acción que el caller (UI o test harness) debe ejecutar tras un evento de relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelayAction {
    None,
    Dispatch {
        relay_id: String,
        target_thread_id: String,
        prompt: String,
        delay_secs: u64,
        round: u32,
        next_leg: RelayLeg,
    },
    Notify {
        relay_id: String,
        target_thread_id: String,
        message: String,
        final_state: RelayState,
    },
}

/// Extrae el último bloque fenced ```` ```<tag> ... ``` ```` si existe; si no, devuelve el mensaje completo.
pub fn extract_fenced_block(text: &str, tag: Option<&str>) -> String {
    let Some(wanted) = tag.map(str::trim).filter(|s| !s.is_empty()) else {
        return text.trim().to_string();
    };
    let wanted_lc = wanted.to_ascii_lowercase();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    let mut found: Option<String> = None;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            if lang == wanted_lc {
                let mut body = Vec::new();
                i += 1;
                while i < lines.len() && !lines[i].trim().starts_with("```") {
                    body.push(lines[i]);
                    i += 1;
                }
                let extracted = body.join("\n").trim().to_string();
                if !extracted.is_empty() {
                    found = Some(extracted);
                }
            }
        }
        i += 1;
    }
    found.unwrap_or_else(|| text.trim().to_string())
}

pub fn render_template(template: &str, output: &str) -> String {
    if template.trim().is_empty() {
        output.to_string()
    } else if template.contains("{{output}}") {
        template.replace("{{output}}", output)
    } else {
        format!("{template}\n\n{output}")
    }
}

pub fn hash_output(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.trim().as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn matches_stop_phrase<'a>(text: &str, phrases: &'a [String]) -> Option<&'a str> {
    let hay = text.to_ascii_lowercase();
    phrases.iter().find_map(|p| {
        let needle = p.trim();
        (!needle.is_empty() && hay.contains(&needle.to_ascii_lowercase())).then_some(needle)
    })
}

pub fn is_rate_limit_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("rate limit")
        || low.contains("rate_limit")
        || low.contains("429")
        || low.contains("quota")
        || low.contains("cuota")
        || low.contains("too many requests")
        || low.contains("overloaded")
}

pub fn is_permission_or_approval_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("sin permiso en modo headless")
        || low.contains("auto-denied")
        || low.contains("permission")
        || low.contains("awaiting_approval")
        || low.contains("approval")
        || low.contains("bloqueó acción")
}

/// Backoff exponencial para errores de cuota/rate-limit: 60s, 300s, 900s.
pub fn backoff_secs_for_error(consecutive_errors: u32) -> u64 {
    match consecutive_errors {
        0 | 1 => 60,
        2 => 300,
        _ => 900,
    }
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}
