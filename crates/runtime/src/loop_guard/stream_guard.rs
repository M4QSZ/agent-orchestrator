//! Guardias de stream en vivo: repetición triple degenerada y bloques de código gravemente desbalanceados.

/// Guardia estática mid-stream: envuelve `StreamRepetitionGuard` y detecta bloques cerrados
/// con delimitadores severamente desbalanceados antes de desperdiciar más tokens.
#[derive(Debug, Default)]
pub struct MidStreamGuard {
    rep: StreamRepetitionGuard,
    buffer: String,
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
        self.buffer.push_str(delta);
        if self.buffer.len() > 8_000 {
            let mut cut = self.buffer.len() - 8_000;
            while !self.buffer.is_char_boundary(cut) {
                cut += 1;
            }
            self.buffer.drain(..cut);
        }
        if let Some(reason) = self.inspect_closed_fences() {
            self.last_reason = Some(reason);
            return true;
        }
        false
    }

    pub fn last_reason(&self) -> Option<&str> {
        self.last_reason.as_deref()
    }

    fn inspect_closed_fences(&self) -> Option<String> {
        if !self.buffer.contains("```") {
            return None;
        }
        let mut parts = self.buffer.split("```");
        let _outside = parts.next();
        let mut idx = 0usize;
        while let Some(block) = parts.next() {
            idx += 1;
            if idx % 2 == 1 && parts.clone().next().is_some() {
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
    for block in min_block_bytes..=max_block {
        let c = &bytes[len - block..len];
        let b = &bytes[len - 2 * block..len - block];
        if b == c {
            let a = &bytes[len - 3 * block..len - 2 * block];
            if a == c {
                return true;
            }
        }
    }
    false
}
