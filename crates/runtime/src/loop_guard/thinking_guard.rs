//! Cortacircuitos para razonamiento circular (`ThinkingDelta`) y fallos consecutivos rápidos.

use super::normalize::{fnv1a64, normalize_error_signature};

/// Freno determinista ($0) para bucles circulares de duda en bloques `ThinkingDelta`
/// antes de quemar miles de tokens de razonamiento sin invocar ninguna herramienta.
#[derive(Debug, Default)]
pub struct ThinkingLoopGuard {
    total_chars: usize,
    chars_since_tool: usize,
    hedging_streak: u16,
    recent_tail: String,
    last_reason: Option<String>,
}

impl ThinkingLoopGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total_chars(&self) -> usize {
        self.total_chars
    }

    pub fn last_reason(&self) -> Option<&str> {
        self.last_reason.as_deref()
    }

    /// Reinicia los contadores de giro cuando el modelo ejecuta una herramienta real.
    pub fn record_tool_call(&mut self) {
        self.chars_since_tool = 0;
        self.hedging_streak = 0;
        self.recent_tail.clear();
    }

    /// Alimenta un fragmento de `ThinkingDelta` y devuelve `Some(motivo)` si gira sin avanzar.
    pub fn push_and_check(&mut self, chunk: &str) -> Option<&str> {
        if chunk.is_empty() {
            return None;
        }
        self.total_chars = self.total_chars.saturating_add(chunk.len());
        self.chars_since_tool = self.chars_since_tool.saturating_add(chunk.len());
        self.recent_tail.push_str(chunk);
        if self.recent_tail.len() > 2400 {
            let keep_from = self.recent_tail.len() - 1200;
            let mut idx = keep_from;
            while idx < self.recent_tail.len() && !self.recent_tail.is_char_boundary(idx) {
                idx += 1;
            }
            self.recent_tail = self.recent_tail[idx..].to_string();
        }
        let low = chunk.to_ascii_lowercase();
        const HEDGE_CUES: &[&str] = &[
            "wait, let me",
            "actually, wait",
            "no, wait",
            "let me double check",
            "let me re-check",
            "let me check again",
            "hmm, wait",
            "espera, déjame",
            "en realidad, espera",
        ];
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for cue in HEDGE_CUES {
            for (start, m) in low.match_indices(cue) {
                spans.push((start, start + m.len()));
            }
        }
        spans.sort_unstable();
        let mut hits: u16 = 0;
        let mut prev_end: usize = 0;
        for (start, end) in spans {
            if hits == 0 || start >= prev_end {
                hits = hits.saturating_add(1);
                prev_end = end;
            } else if end > prev_end {
                prev_end = end;
            }
        }
        if hits > 0 {
            self.hedging_streak = self.hedging_streak.saturating_add(hits);
            if self.hedging_streak >= 6 {
                self.last_reason = Some(format!(
                    "Thinking Loop-Breaker: {} vueltas circulares de duda sin ejecutar ninguna herramienta ({} chars).",
                    self.hedging_streak, self.chars_since_tool
                ));
                return self.last_reason.as_deref();
            }
        }
        if self.chars_since_tool >= 18_000 {
            self.last_reason = Some(format!(
                "Thinking Loop-Breaker: {} chars de razonamiento continuo sin llamadas a herramientas.",
                self.chars_since_tool
            ));
            return self.last_reason.as_deref();
        }
        None
    }
}

/// Guardia de escalado rápido cuando la misma herramienta falla 2 veces seguidas con igual error.
#[derive(Debug, Default)]
pub struct ConsecutiveFailGuard {
    last_key: Option<(String, u64)>,
    streak: u8,
}

impl ConsecutiveFailGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_success(&mut self) {
        self.last_key = None;
        self.streak = 0;
    }

    /// Devuelve `Some(motivo)` al repetir 2 veces consecutivas el mismo fallo normalizado.
    pub fn record_failure(&mut self, tool: &str, message: &str) -> Option<String> {
        let sig = fnv1a64(normalize_error_signature(message).as_bytes());
        let key = (tool.to_string(), sig);
        if self.last_key.as_ref() == Some(&key) {
            self.streak = self.streak.saturating_add(1);
        } else {
            self.last_key = Some(key);
            self.streak = 1;
        }
        if self.streak >= 2 {
            let preview: String = message
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(120)
                .collect();
            Some(format!(
                "Fast-Escalate: `{tool}` falló {}× seguidas con el mismo error ({preview}).",
                self.streak
            ))
        } else {
            None
        }
    }
}
