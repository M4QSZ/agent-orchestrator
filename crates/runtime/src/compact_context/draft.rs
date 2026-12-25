//! Borrador editable de handoff bloque a bloque con presupuesto exacto de tokens por sección.

use super::HEADING;
use super::text::{Capsule, HistoryTurn, excerpt};

/// Sección individual activable/desactivable en la vista previa de handoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffSection {
    pub id: String,
    pub label: String,
    pub content: String,
    pub tokens: usize,
    pub enabled: bool,
}

/// Conjunto editable de bloques de handoff antes de cambiar de motor o compactar.
#[derive(Debug, Clone, Default)]
pub struct HandoffDraft {
    pub sections: Vec<HandoffSection>,
    pub original_bytes: usize,
}

impl HandoffDraft {
    pub fn total_tokens(&self) -> usize {
        self.sections
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.tokens)
            .sum()
    }

    pub fn enabled_count(&self) -> usize {
        self.sections.iter().filter(|s| s.enabled).count()
    }

    /// Renderiza solo las secciones habilitadas como una `Capsule` lista para enviar.
    pub fn render_enabled(&self) -> Capsule {
        let mut out = String::new();
        for sec in self.sections.iter().filter(|s| s.enabled) {
            if out.is_empty() {
                out.push_str(HEADING);
            }
            out.push_str(&sec.label);
            out.push_str(": ");
            out.push_str(&sec.content);
            out.push('\n');
        }
        Capsule {
            text: out,
            original_bytes: self.original_bytes,
        }
    }
}

/// Construye un `HandoffDraft` editable para que el usuario desmarque bloques ruidosos.
pub fn build_handoff_draft(
    turns: &[HistoryTurn<'_>],
    synced: usize,
    request: &str,
    disabled_ids: &std::collections::HashSet<String>,
) -> HandoffDraft {
    let pending = &turns[synced.min(turns.len())..];
    let original_bytes = pending.iter().fold(0usize, |total, turn| {
        total
            .saturating_add(turn.text.trim().len())
            .saturating_add(turn.error.map_or(0, str::len))
            .saturating_add(turn.edited_file.map_or(0, str::len))
    });
    if original_bytes == 0 {
        return HandoffDraft::default();
    }
    let mut sections = Vec::new();
    let mut push_sec = |id: &str, label: &str, value: &str, limit: usize| {
        let clean = excerpt(value, limit);
        if clean.trim().is_empty() {
            return;
        }
        let tokens = (label.len() + clean.len() + 3).div_ceil(3);
        sections.push(HandoffSection {
            id: id.to_string(),
            label: label.to_string(),
            content: clean,
            tokens,
            enabled: !disabled_ids.contains(id),
        });
    };

    let first = (synced == 0)
        .then(|| pending.iter().position(|t| t.user && !t.text.trim().is_empty()))
        .flatten();
    let mut seen_recent = std::collections::HashSet::<String>::new();
    if let Some(ix) = first {
        seen_recent.insert(pending[ix].text.trim().to_ascii_lowercase());
        push_sec("goal", "Objetivo inicial", pending[ix].text, 560);
    }
    let recent: Vec<_> = pending
        .iter()
        .enumerate()
        .rev()
        .filter(|(ix, t)| {
            Some(*ix) != first
                && t.user
                && !t.text.trim().is_empty()
                && seen_recent.insert(t.text.trim().to_ascii_lowercase())
        })
        .take(2)
        .collect();
    for (slot, (_, t)) in recent.iter().rev().enumerate() {
        push_sec(&format!("recent_{slot}"), "Pedido reciente", t.text, 520);
    }
    let mut seen_errors = std::collections::HashSet::<String>::new();
    for (slot, err) in pending
        .iter()
        .rev()
        .filter_map(|t| t.error)
        .filter(|err| {
            let norm = err.trim();
            !norm.is_empty()
                && !super::text::is_transient_provider_error(norm)
                && seen_errors.insert(norm.to_ascii_lowercase())
        })
        .take(2)
        .enumerate()
    {
        push_sec(&format!("error_{slot}"), "Error reciente", err, 250);
    }
    if let Some(t) = pending
        .iter()
        .rev()
        .find(|t| !t.user && !t.text.trim().is_empty())
    {
        push_sec("last_reply", "Último avance comunicado", t.text, 800);
    }
    let mut seen = std::collections::HashSet::new();
    let files: Vec<&str> = pending
        .iter()
        .rev()
        .filter_map(|t| t.edited_file)
        .filter(|f| seen.insert(*f))
        .take(5)
        .collect();
    if !files.is_empty() {
        push_sec("files", "Archivos editados", &files.join(", "), 240);
    }
    let terms = request
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|term| term.len() >= 5)
        .take(16)
        .map(str::to_lowercase)
        .collect::<std::collections::HashSet<_>>();
    let relevant = pending
        .iter()
        .enumerate()
        .rev()
        .take(128)
        .filter(|(ix, t)| {
            t.user && Some(*ix) != first && !recent.iter().any(|(rix, _)| ix == rix)
        })
        .map(|(_, t)| {
            let sample = &t.text[..t.text.floor_char_boundary(t.text.len().min(1_200))];
            let lower = sample.to_lowercase();
            let matching = lower
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|w| terms.contains(*w))
                .collect::<std::collections::HashSet<_>>()
                .len();
            let constraint = ["no ", "nunca ", "siempre ", "solo ", "requisito", "restricción"]
                .iter()
                .any(|p| lower.lines().any(|l| l.trim_start().starts_with(p)));
            (matching + usize::from(constraint) * 2, t.text)
        })
        .filter(|(score, _)| *score > 0)
        .max_by_key(|(score, _)| *score);
    if let Some((_, text)) = relevant {
        push_sec("constraint", "Requisito previo relacionado", text, 450);
    }

    HandoffDraft {
        sections,
        original_bytes,
    }
}
