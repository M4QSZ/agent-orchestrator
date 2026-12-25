//! Construcción de cápsulas de contexto previo y heurística de rebase/compactación.

use super::text::{Capsule, HistoryTurn, append, relativize_path, structural_micro_diff};
use super::{
    CAPSULE_BYTES, CONTEXT_ROT_RATIO_PCT, HEADING, MAX_ACTIVE_CONTEXT_TOKENS, VERBATIM_BYTES,
};

/// Construye una cápsula compacta a partir de los turnos pendientes sin directorio de trabajo.
pub fn build(turns: &[HistoryTurn<'_>], synced: usize, request: &str) -> Capsule {
    build_with_cwd(turns, synced, request, None)
}

/// Construye una cápsula compacta con rutas relativas y micro-diff si se proporciona `cwd`.
pub fn build_with_cwd(
    turns: &[HistoryTurn<'_>],
    synced: usize,
    request: &str,
    cwd: Option<&std::path::Path>,
) -> Capsule {
    let pending = &turns[synced.min(turns.len())..];
    let original_bytes = pending.iter().fold(0usize, |total, turn| {
        total
            .saturating_add(turn.text.trim().len())
            .saturating_add(turn.error.map_or(0, str::len))
            .saturating_add(turn.edited_file.map_or(0, str::len))
    });
    if original_bytes == 0 {
        return Capsule::default();
    }
    let mut out = HEADING.to_owned();
    if original_bytes <= VERBATIM_BYTES && pending.len() <= 8 {
        for turn in pending {
            let label = if turn.user { "Usuario" } else { "Asistente" };
            append(&mut out, label, turn.text, VERBATIM_BYTES);
            append(&mut out, "Error", turn.error.unwrap_or_default(), VERBATIM_BYTES);
            append(
                &mut out,
                "Archivo editado",
                turn.edited_file.unwrap_or_default(),
                VERBATIM_BYTES,
            );
        }
    } else {
        let first = (synced == 0)
            .then(|| pending.iter().position(|turn| turn.user && !turn.text.trim().is_empty()))
            .flatten();
        let mut seen_recent = std::collections::HashSet::<String>::new();
        if let Some(index) = first {
            seen_recent.insert(pending[index].text.trim().to_ascii_lowercase());
            append(&mut out, "Objetivo inicial", pending[index].text, 560);
        }
        let recent: Vec<_> = pending
            .iter()
            .enumerate()
            .rev()
            .filter(|(index, turn)| {
                Some(*index) != first
                    && turn.user
                    && !turn.text.trim().is_empty()
                    && seen_recent.insert(turn.text.trim().to_ascii_lowercase())
            })
            .take(2)
            .collect();
        for (_, turn) in recent.iter().rev() {
            append(&mut out, "Pedido reciente", turn.text, 520);
        }
        let mut seen_errors = std::collections::HashSet::<String>::new();
        for error in pending
            .iter()
            .rev()
            .filter_map(|turn| turn.error)
            .filter(|err| {
                let norm = err.trim();
                !norm.is_empty()
                    && !super::text::is_transient_provider_error(norm)
                    && seen_errors.insert(norm.to_ascii_lowercase())
            })
            .take(2)
        {
            append(&mut out, "Error reciente", error, 250);
        }
        if let Some(turn) = pending
            .iter()
            .rev()
            .find(|turn| !turn.user && !turn.text.trim().is_empty())
        {
            append(&mut out, "Último avance comunicado", turn.text, 800);
        }
        let mut seen = std::collections::HashSet::new();
        let edited_files: Vec<&str> = pending
            .iter()
            .rev()
            .filter_map(|turn| turn.edited_file)
            .filter(|file| seen.insert(*file))
            .take(3)
            .collect();
        for file in &edited_files {
            let rel = relativize_path(file, cwd);
            append(&mut out, "Archivo editado", &rel, 150);
        }
        if let Some(dir) = cwd
            && !edited_files.is_empty()
        {
            let micro = structural_micro_diff(dir, &edited_files, 600);
            if !micro.is_empty() {
                append(&mut out, "Micro-diff reciente", &micro, 620);
            }
        }
        let terms = request
            .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
            .filter(|term| term.len() >= 3)
            .take(20)
            .map(str::to_lowercase)
            .collect::<std::collections::HashSet<_>>();
        let last_assistant_ix = pending
            .iter()
            .rposition(|turn| !turn.user && !turn.text.trim().is_empty());
        let relevant = pending
            .iter()
            .enumerate()
            .rev()
            .take(128)
            .filter(|(index, turn)| {
                turn.user
                    && Some(*index) != first
                    && !recent.iter().any(|(recent_index, _)| index == recent_index)
            })
            .map(|(_, turn)| {
                let sample = &turn.text[..turn.text.floor_char_boundary(turn.text.len().min(1_200))];
                let lower = sample.to_lowercase();
                let matching = lower
                    .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
                    .filter(|word| terms.contains(*word))
                    .collect::<std::collections::HashSet<_>>()
                    .len();
                let constraint = ["no ", "nunca ", "siempre ", "solo ", "requisito", "restricción"]
                    .iter()
                    .any(|prefix| lower.lines().any(|line| line.trim_start().starts_with(prefix)));
                (matching + usize::from(constraint) * 2, turn.text)
            })
            .filter(|(score, _)| *score > 0)
            .max_by_key(|(score, _)| *score);
        if let Some((_, text)) = relevant {
            append(&mut out, "Requisito previo relacionado", text, 450);
        }
        if !terms.is_empty() {
            let matched_prior = pending
                .iter()
                .enumerate()
                .rev()
                .take(128)
                .filter(|(index, turn)| !turn.user && Some(*index) != last_assistant_ix)
                .map(|(_, turn)| {
                    let file_bonus = turn
                        .edited_file
                        .map(|f| {
                            let fl = f.to_lowercase();
                            usize::from(terms.iter().any(|t| fl.contains(t))) * 3
                        })
                        .unwrap_or(0);
                    let body = format!(
                        "{} {}",
                        turn.text.chars().take(600).collect::<String>(),
                        turn.error.unwrap_or_default()
                    );
                    let low = body.to_lowercase();
                    let hits = low
                        .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
                        .filter(|w| terms.contains(*w))
                        .collect::<std::collections::HashSet<_>>()
                        .len();
                    (hits + file_bonus, turn)
                })
                .filter(|(score, _)| *score >= 2)
                .max_by_key(|(score, _)| *score);
            if let Some((_, turn)) = matched_prior {
                let mut note = String::new();
                if let Some(f) = turn.edited_file {
                    note.push_str(&format!("[{f}] "));
                }
                note.push_str(turn.text.trim());
                if let Some(err) = turn.error {
                    note.push_str(&format!(" | error: {err}"));
                }
                append(&mut out, "Contexto histórico relevante a esta consulta", &note, 420);
            }
        }
    }
    if let Some(dir) = cwd
        && dir.join(".cockpit").join("hooks.json").is_file()
    {
        let out_hook = crate::hooks::run_lifecycle_hooks(
            dir,
            crate::hooks::HookEvent::PreCompact,
            "compact_context",
            &serde_json::json!({
                "pending_turns": pending.len(),
                "original_bytes": original_bytes,
            }),
        );
        if let Some(note) = out_hook.format_notes() {
            append(&mut out, "Hook PreCompact", &note, 360);
        }
    }
    if out == HEADING {
        out.clear();
    }
    Capsule {
        text: out,
        original_bytes,
    }
}

/// Motivo por el que Cockpit recomienda rebasar o compactar la sesión activa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebaseReason {
    NearWindow,
    ColdContext,
    Requested,
}

/// Determina si conviene rebasar la sesión por proximidad a ventana o por caché frío
/// usando los umbrales globales heredados.
pub fn rebase_reason(samples: [(u64, u64); 2], window: Option<u64>) -> Option<RebaseReason> {
    if let Some(window) = window.filter(|window| *window > 0) {
        let threshold = (window.saturating_mul(CONTEXT_ROT_RATIO_PCT) / 100)
            .min(MAX_ACTIVE_CONTEXT_TOKENS);
        if samples
            .iter()
            .all(|(fresh, cached)| fresh.saturating_add(*cached) >= threshold)
        {
            return Some(RebaseReason::NearWindow);
        }
    }
    if samples
        .iter()
        .all(|(fresh, cached)| *fresh >= 12_000 && *fresh >= cached.div_ceil(3))
        && crate::router::break_even(samples, 0.1, CAPSULE_BYTES.div_ceil(3) as u64).is_some()
    {
        return Some(RebaseReason::ColdContext);
    }
    None
}

/// Determina si conviene rebasar la sesión calibrado por `CompactionProfile` (techo por familia,
/// piso mínimo >=24K para open-weight y `cache_read_ratio` real del proveedor).
pub fn rebase_reason_with_profile(
    samples: [(u64, u64); 2],
    window: Option<u64>,
    profile: super::profile::CompactionProfile,
) -> Option<RebaseReason> {
    let threshold = profile.near_window_threshold(window);
    if samples
        .iter()
        .all(|(fresh, cached)| fresh.saturating_add(*cached) >= threshold)
    {
        return Some(RebaseReason::NearWindow);
    }
    if samples.iter().all(|(fresh, cached)| {
        fresh.saturating_add(*cached) >= profile.min_token_floor
            && *fresh >= 12_000
            && *fresh >= cached.div_ceil(3)
    }) && crate::router::break_even(
        samples,
        profile.cache_read_ratio,
        profile.handoff_bytes.div_ceil(3) as u64,
    )
    .is_some()
    {
        return Some(RebaseReason::ColdContext);
    }
    None
}
