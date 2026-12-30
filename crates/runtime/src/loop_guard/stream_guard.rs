//! Guardias de stream en vivo: repetición triple degenerada y bloques de código gravemente desbalanceados.

/// Guardia estática mid-stream: envuelve `StreamRepetitionGuard` y detecta bloques cerrados
/// con delimitadores severamente desbalanceados antes de desperdiciar más tokens.
#[derive(Debug, Default)]
pub struct MidStreamGuard {
    rep: StreamRepetitionGuard,
    buffer: String,
    scanned_fence_pairs: usize,
    last_reason: Option<String>,
}

impl MidStreamGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Alimenta un delta de texto y devuelve `true` si el stream debe abortarse temprano.
    pub fn push_and_check(&mut self, delta: &str) -> bool {
        if self.rep.push_and_check(delta) {
            self.last_reason = Some("Triple-repetition loop detected in live stream.".into());
            return true;
        }
        if delta.is_empty() {
            return false;
        }
        let has_backtick = delta.as_bytes().contains(&b'`');
        self.buffer.push_str(delta);
        if self.buffer.len() > 8_000 {
            let mut cut = self.buffer.len() - 8_000;
            while !self.buffer.is_char_boundary(cut) {
                cut += 1;
            }
            let drained_fences = self.buffer[..cut].matches("```").count();
            self.buffer.drain(..cut);
            if drained_fences > 0 {
                self.scanned_fence_pairs =
                    self.scanned_fence_pairs.saturating_sub(drained_fences / 2);
            }
        }
        if has_backtick && let Some(reason) = self.inspect_closed_fences() {
            self.last_reason = Some(reason);
            return true;
        }
        false
    }

    pub fn last_reason(&self) -> Option<&str> {
        self.last_reason.as_deref()
    }

    fn inspect_closed_fences(&mut self) -> Option<String> {
        if !self.buffer.contains("```") {
            return None;
        }
        let mut parts = self.buffer.split("```");
        let _outside = parts.next();
        let mut idx = 0usize;
        while let Some(block) = parts.next() {
            idx += 1;
            if idx % 2 == 1 && parts.clone().next().is_some() {
                let pair_idx = idx / 2;
                if pair_idx < self.scanned_fence_pairs {
                    continue;
                }
                self.scanned_fence_pairs = pair_idx + 1;
                let first_line = block
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let body = block.split_once('\n').map(|(_, b)| b).unwrap_or(block);
                if body.len() >= 400
                    && matches!(
                        first_line.as_str(),
                        "rust" | "rs" | "ts" | "typescript" | "js" | "javascript" | "json"
                    )
                {
                    let bal = crate::code_intel::check_delimiter_balance(body);
                    if bal.brace_diff.abs() >= 6 || bal.paren_diff.abs() >= 8 {
                        return Some(format!(
                            "Mid-Stream Static Rollback: severely unbalanced delimiters in `{first_line}` block (braces={}, parens={}).",
                            bal.brace_diff, bal.paren_diff
                        ));
                    }
                }
            }
        }
        None
    }
}

/// Detecta bucles degenerados de salida LLM (bloque >= 120 bytes repetido 3 veces seguidas).
#[derive(Debug, Default)]
pub struct StreamRepetitionGuard {
    tail: String,
    bytes_since_check: usize,
}

impl StreamRepetitionGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Alimenta un delta de texto y devuelve `true` si el stream entró en repetición 3x.
    pub fn push_and_check(&mut self, delta: &str) -> bool {
        if delta.is_empty() {
            return false;
        }
        self.tail.push_str(delta);
        if self.tail.len() > 2_400 {
            let mut cut = self.tail.len() - 2_400;
            while !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.tail.drain(..cut);
        }
        self.bytes_since_check += delta.len();
        if self.tail.len() < 120 * 3 || self.bytes_since_check < 32 {
            return false;
        }
        self.bytes_since_check = 0;
        has_triple_repeat(&self.tail, 120)
    }
}

fn has_triple_repeat(s: &str, min_block_bytes: usize) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len < min_block_bytes * 3 {
        return false;
    }
    let max_block = (len / 3).min(600);
    let tail8 = &bytes[len - 8..len];
    for block in min_block_bytes..=max_block {
        let b_end = len - block;
        if &bytes[b_end - 8..b_end] != tail8 {
            continue;
        }
        let a_end = len - 2 * block;
        if &bytes[a_end - 8..a_end] != tail8 {
            continue;
        }
        let c = &bytes[b_end..len];
        if &bytes[a_end..b_end] == c && &bytes[len - 3 * block..a_end] == c {
            return true;
        }
    }
    false
}
