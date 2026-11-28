//! Clasificador determinista de fallos de caja negra y analizador de huellas conductuales.

use std::collections::HashMap;

use super::types::{BehavioralGroupStats, BehavioralReport, TrajectoryTrace};

/// Clasifica el motivo dominante de fallo a partir de la secuencia de herramientas (`$0` tokens).
pub fn classify_failure_signature(
    tool_sequence: &[String],
    tool_failures: u32,
    thinking_aborted: bool,
    loop_aborted: bool,
    timed_out: bool,
    success: bool,
) -> Option<String> {
    if success {
        return None;
    }
    if thinking_aborted {
        return Some("thinking_spin".into());
    }
    if loop_aborted {
        return Some("consecutive_tool_fail_or_loop".into());
    }
    if timed_out {
        return Some("timeout".into());
    }
    let first_write = tool_sequence.iter().position(|t| {
        let low = t.to_ascii_lowercase();
        low.contains("patch") || low.contains("edit") || low.contains("write")
    });
    let first_read = tool_sequence.iter().position(|t| {
        let low = t.to_ascii_lowercase();
        low.contains("read")
            || low.contains("search")
            || low.contains("fast_context")
            || low.contains("skeleton")
    });
    if let Some(w_idx) = first_write
        && first_read.is_none_or(|r_idx| w_idx < r_idx)
    {
        return Some("blind_patch_no_read".into());
    }
    if tool_failures >= 2 {
        return Some("repeated_tool_error".into());
    }
    if tool_sequence.is_empty() {
        return Some("no_tool_action".into());
    }
    Some("unverified_or_exit_nonzero".into())
}

/// Analiza `trace_log.jsonl` en Rust puro generando matriz modelo × tarea y pistas conductuales.
pub fn analyze_behavioral_fingerprints(traces: &[TrajectoryTrace]) -> BehavioralReport {
    if traces.is_empty() {
        return BehavioralReport::default();
    }
    let total = traces.len();
    let total_pass = traces.iter().filter(|t| t.success).count();
    let early_aborts = traces
        .iter()
        .filter(|t| t.thinking_aborted || t.loop_aborted)
        .count();
    let open_cot_traces = traces.iter().filter(|t| t.thinking_chars >= 200).count();
    let black_box_traces = total.saturating_sub(open_cot_traces);

    let mut sig_counts: HashMap<String, usize> = HashMap::new();
    let mut grouped: HashMap<(String, String), Vec<&TrajectoryTrace>> = HashMap::new();
    for tr in traces {
        if let Some(sig) = tr.failure_signature.as_deref() {
            *sig_counts.entry(sig.to_string()).or_insert(0) += 1;
        }
        grouped
            .entry((tr.model.clone(), tr.task_class.clone()))
            .or_default()
            .push(tr);
    }

    let mut matrix = Vec::new();
    let mut hints = Vec::new();
    for ((model, task_class), items) in grouped {
        let runs = items.len();
        let passes = items.iter().filter(|t| t.success).count();
        let pass_rate_pct = 100.0 * passes as f32 / runs as f32;
        let avg_tokens = items
            .iter()
            .map(|t| t.input_tokens + t.output_tokens)
            .sum::<u64>()
            / runs as u64;
        let avg_latency_ms = items.iter().map(|t| t.latency_ms).sum::<u64>() / runs as u64;
        let avg_thinking_chars = items.iter().map(|t| t.thinking_chars).sum::<usize>() / runs;
        let mut local_sigs: HashMap<&str, usize> = HashMap::new();
        for it in &items {
            if let Some(s) = it.failure_signature.as_deref() {
                *local_sigs.entry(s).or_insert(0) += 1;
            }
        }
        let top_sig = local_sigs
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|(s, _)| s.to_string());
        if runs >= 3 && pass_rate_pct < 60.0
            && let Some(ref sig) = top_sig
        {
            hints.push(format!(
                "`{model}` en `{task_class}`: pass@1 {:.0}% ({passes}/{runs}), patrón dominante `{sig}`.",
                pass_rate_pct
            ));
        }
        matrix.push(BehavioralGroupStats {
            model,
            task_class,
            runs,
            passes,
            pass_rate_pct,
            avg_tokens,
            avg_latency_ms,
            avg_thinking_chars,
            top_failure_signature: top_sig,
        });
    }
    matrix.sort_by(|a, b| b.runs.cmp(&a.runs).then_with(|| a.model.cmp(&b.model)));
    hints.sort();

    BehavioralReport {
        total_traces: total,
        overall_pass_rate_pct: 100.0 * total_pass as f32 / total as f32,
        early_aborts_count: early_aborts,
        open_cot_traces,
        black_box_traces,
        failure_signature_counts: sig_counts,
        model_task_matrix: matrix,
        behavioral_hints: hints,
    }
}
