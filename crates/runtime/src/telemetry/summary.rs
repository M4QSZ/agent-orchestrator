//! Agregación de métricas de telemetría, detección de anomalías, poda de tools y destilación de estilo.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::store::{load_eval_cases, load_events};
use super::types::{
    EvalCase, TelemetryEvent, TelemetrySummary, ToolHealthRow, VerticalHealthRow,
};

/// Devuelve herramientas no esenciales que no se han usado nunca tras una muestra suficiente.
pub fn prunable_zero_use_tools(
    all_tools: &[&str],
    core_keep: &[&str],
    min_total_runs: usize,
) -> Vec<String> {
    zero_use_tools(&load_events(), all_tools, core_keep, min_total_runs)
}

pub(super) fn zero_use_tools(
    events: &[TelemetryEvent],
    all_tools: &[&str],
    core_keep: &[&str],
    min_total_runs: usize,
) -> Vec<String> {
    let mut total_runs = 0;
    let mut used_tools = HashSet::new();
    for event in events {
        if let TelemetryEvent::ToolRun { tool, .. } = event {
            total_runs += 1;
            used_tools.insert(tool.as_str());
        }
    }
    if total_runs < min_total_runs {
        return Vec::new();
    }

    all_tools
        .iter()
        .copied()
        .filter(|tool| !core_keep.contains(tool) && !used_tools.contains(tool))
        .map(str::to_owned)
        .collect()
}

/// Detecta picos de consumo (`>3x` promedio) o bucles de solo lectura sin ediciones.
pub fn detect_turn_anomaly(
    turn_tokens: u64,
    rolling_avg_tokens: u64,
    tool_calls: u32,
    modified_files: u32,
) -> Option<String> {
    if rolling_avg_tokens >= 15_000 && turn_tokens > rolling_avg_tokens.saturating_mul(3) {
        return Some(format!(
            "Quema anómala ({} tok > 3x promedio {})",
            turn_tokens, rolling_avg_tokens
        ));
    }
    if tool_calls >= 18 && modified_files == 0 && turn_tokens >= 40_000 {
        return Some(format!(
            "Posible bucle de lectura ({tool_calls} pasos sin editar archivos)"
        ));
    }
    None
}

/// Construye un `TelemetrySummary` con tasas de aceptación, peores tools, ahorros e insights.
pub fn summarize(
    events: &[TelemetryEvent],
    evals: &[EvalCase],
    cutoff_utc: Option<i64>,
) -> TelemetrySummary {
    let mut out = TelemetrySummary {
        eval_cases_count: evals
            .iter()
            .filter(|e| cutoff_utc.is_none_or(|c| e.ts_utc >= c))
            .count(),
        ..Default::default()
    };

    let mut tool_map: HashMap<String, (u32, u32, u64)> = HashMap::new();
    let mut savings_map: HashMap<String, (u64, u32)> = HashMap::new();
    let mut vertical_map: HashMap<String, (u32, u32, u64)> = HashMap::new();
    let mut ttft_samples: Vec<u64> = Vec::new();
    let mut tps_sum = 0.0f64;
    let mut cache_hit_sum = 0.0f64;
    let mut mobile_total = 0u32;
    let mut mobile_lan = 0u32;

    for ev in events {
        let ts = match ev {
            TelemetryEvent::ToolRun { ts_utc, .. }
            | TelemetryEvent::DiffFeedback { ts_utc, .. }
            | TelemetryEvent::BurnAnomaly { ts_utc, .. }
            | TelemetryEvent::QuotaFailover { ts_utc, .. }
            | TelemetryEvent::TokenSaving { ts_utc, .. }
            | TelemetryEvent::TurnTiming { ts_utc, .. }
            | TelemetryEvent::SessionCrash { ts_utc, .. }
            | TelemetryEvent::MobileTransport { ts_utc, .. }
            | TelemetryEvent::VerticalWorkflow { ts_utc, .. }
            | TelemetryEvent::LongRun { ts_utc, .. }
            | TelemetryEvent::SilentFailure { ts_utc, .. }
            | TelemetryEvent::UiJank { ts_utc, .. } => *ts_utc,
        };
        if cutoff_utc.is_some_and(|c| ts < c) {
            continue;
        }
        match ev {
            TelemetryEvent::ToolRun {
                tool,
                ok,
                latency_ms,
                ..
            } => {
                out.total_tool_calls += 1;
                if !ok {
                    out.failed_tool_calls += 1;
                }
                let entry = tool_map.entry(tool.clone()).or_insert((0, 0, 0));
                entry.0 += 1;
                if !ok {
                    entry.1 += 1;
                }
                entry.2 = entry.2.saturating_add(*latency_ms);
            }
            TelemetryEvent::DiffFeedback {
                accepted, hunks, ..
            } => {
                let n = (*hunks).max(1);
                if *accepted {
                    out.diff_accepted += n;
                } else {
                    out.diff_rejected += n;
                }
            }
            TelemetryEvent::BurnAnomaly { .. } => {
                out.burn_anomalies += 1;
            }
            TelemetryEvent::QuotaFailover { .. } => {
                out.quota_failovers += 1;
            }
            TelemetryEvent::TokenSaving {
                source,
                raw_bytes,
                kept_bytes,
                est_tokens_saved,
                ..
            } => {
                out.total_bytes_saved = out
                    .total_bytes_saved
                    .saturating_add(raw_bytes.saturating_sub(*kept_bytes));
                out.total_tokens_saved = out.total_tokens_saved.saturating_add(*est_tokens_saved);
                let entry = savings_map.entry(source.clone()).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(*est_tokens_saved);
                entry.1 += 1;
            }
            TelemetryEvent::TurnTiming {
                ttft_ms,
                tokens_per_sec,
                cache_hit_ratio_pct,
                ..
            } => {
                ttft_samples.push(*ttft_ms);
                tps_sum += f64::from(*tokens_per_sec);
                cache_hit_sum += f64::from(*cache_hit_ratio_pct);
            }
            TelemetryEvent::SessionCrash { .. } => {
                out.session_crashes += 1;
            }
            TelemetryEvent::MobileTransport {
                route,
                failover_triggered,
                ..
            } => {
                mobile_total += 1;
                if route.eq_ignore_ascii_case("lan") {
                    mobile_lan += 1;
                }
                if *failover_triggered {
                    out.mobile_failovers += 1;
                }
            }
            TelemetryEvent::VerticalWorkflow {
                domain,
                ok,
                duration_ms,
                ..
            } => {
                let entry = vertical_map.entry(domain.clone()).or_insert((0, 0, 0));
                entry.0 += 1;
                if *ok {
                    entry.1 += 1;
                }
                entry.2 = entry.2.saturating_add(*duration_ms);
            }
            TelemetryEvent::LongRun { action, .. } => {
                out.long_run_events += 1;
                if action == "watchdog" {
                    out.long_run_watchdogs += 1;
                } else if action == "verify_fail" {
                    out.long_run_verify_fails += 1;
                }
            }
            TelemetryEvent::SilentFailure { .. } => {
                out.silent_failures += 1;
            }
            TelemetryEvent::UiJank {
                slow_frames,
                max_frame_ms,
                ..
            } => {
                out.ui_jank_frames = out.ui_jank_frames.saturating_add(*slow_frames);
                out.max_ui_frame_ms = out.max_ui_frame_ms.max(*max_frame_ms);
            }
        }
    }
    let mut savings_rows: Vec<(String, u64, u32)> = savings_map
        .into_iter()
        .map(|(s, (tok, n))| (s, tok, n))
        .collect();
    savings_rows.sort_by(|a, b| b.1.cmp(&a.1));
    out.savings_by_source = savings_rows;

    let total_diffs = out.diff_accepted + out.diff_rejected;
    if total_diffs > 0 {
        out.diff_acceptance_pct = Some((out.diff_accepted as f32 / total_diffs as f32) * 100.0);
    }
    if out.total_tool_calls > 0 {
        out.tool_failure_pct =
            (out.failed_tool_calls as f32 / out.total_tool_calls as f32) * 100.0;
    }

    let mut tool_rows: Vec<ToolHealthRow> = tool_map
        .into_iter()
        .map(|(tool, (calls, failures, total_ms))| ToolHealthRow {
            tool,
            calls,
            failures,
            fail_rate_pct: if calls > 0 {
                (failures as f32 / calls as f32) * 100.0
            } else {
                0.0
            },
            avg_latency_ms: if calls > 0 {
                total_ms / u64::from(calls)
            } else {
                0
            },
        })
        .collect();
    tool_rows.sort_by(|a, b| {
        b.failures
            .cmp(&a.failures)
            .then_with(|| b.fail_rate_pct.total_cmp(&a.fail_rate_pct))
            .then_with(|| b.calls.cmp(&a.calls))
    });
    out.top_problem_tools = tool_rows.into_iter().take(5).collect();

    if !ttft_samples.is_empty() {
        ttft_samples.sort_unstable();
        let n = ttft_samples.len();
        let sum: u64 = ttft_samples.iter().copied().sum();
        out.avg_ttft_ms = Some(sum / n as u64);
        let p95_ix = ((n * 95).saturating_sub(1)) / 100;
        out.p95_ttft_ms = Some(ttft_samples[p95_ix.min(n - 1)]);
        out.avg_tokens_per_sec = Some((tps_sum / n as f64) as f32);
        out.avg_cache_hit_pct = Some((cache_hit_sum / n as f64) as f32);
    }
    if mobile_total > 0 {
        out.mobile_lan_pct = Some((mobile_lan as f32 / mobile_total as f32) * 100.0);
    }
    let mut v_rows: Vec<VerticalHealthRow> = vertical_map
        .into_iter()
        .map(|(domain, (runs, ok_runs, dur))| VerticalHealthRow {
            domain,
            runs,
            ok_runs,
            pass_rate_pct: if runs > 0 {
                (ok_runs as f32 / runs as f32) * 100.0
            } else {
                0.0
            },
            avg_duration_ms: if runs > 0 { dur / u64::from(runs) } else { 0 },
        })
        .collect();
    v_rows.sort_by(|a, b| b.runs.cmp(&a.runs).then_with(|| a.domain.cmp(&b.domain)));
    out.vertical_health = v_rows;

    if let Some(acc) = out.diff_acceptance_pct {
        if acc < 70.0 && total_diffs >= 4 {
            out.product_insights.push(format!(
                "Aceptación de diffs baja ({acc:.0}%): revisa los {} casos capturados en evals.jsonl para afinar reglas o subir tier.",
                out.eval_cases_count
            ));
        } else if acc >= 85.0 && total_diffs >= 4 {
            out.product_insights.push(format!(
                "Alta precisión de ediciones ({acc:.0}% de diffs aceptados sin revertir)."
            ));
        }
    }
    if let Some(worst) = out.top_problem_tools.first().filter(|t| t.failures >= 2) {
        out.product_insights.push(format!(
            "Herramienta con más fallos: `{}` ({}/{} fallos · {:.0}%) — candidata #1 para endurecer.",
            worst.tool, worst.failures, worst.calls, worst.fail_rate_pct
        ));
    }
    if out.burn_anomalies > 0 {
        out.product_insights.push(format!(
            "{} turno(s) con quema anómala (>3x o bucle): activa Compactar o delega lecturas a $0.",
            out.burn_anomalies
        ));
    }
    if out.quota_failovers > 0 {
        out.product_insights.push(format!(
            "Auto-Failover rescató {} turno(s) sin perder el hilo al agotarse una cuota.",
            out.quota_failovers
        ));
    }
    if let Some(p95) = out.p95_ttft_ms
        && p95 > 4_000
    {
        out.product_insights.push(format!(
            "Latencia al primer token p95 elevada ({p95} ms): prioriza modelos Flash/mini en tareas rápidas."
        ));
    }
    if let Some(hit) = out.avg_cache_hit_pct
        && hit < 40.0
    {
        out.product_insights.push(format!(
            "Acierto de KV-cache bajo ({hit:.0}%): evita mutar prompts del sistema a mitad del hilo."
        ));
    }
    if out.session_crashes > 0 {
        out.product_insights.push(format!(
            "Se registraron {} cierre(s) anómalo(s) locales; revisa logs para endurecer estabilidad.",
            out.session_crashes
        ));
    }
    if out.silent_failures > 0 {
        out.product_insights.push(format!(
            "{} fallo(s) silencioso(s) capturado(s) (respuesta vacía, desync o NDJSON malformado).",
            out.silent_failures
        ));
    }
    if out.long_run_watchdogs > 0 {
        out.product_insights.push(format!(
            "Watchdog rescató {} hang(s) silencioso(s) en sesiones largas.",
            out.long_run_watchdogs
        ));
    }
    if out.ui_jank_frames >= 5 {
        out.product_insights.push(format!(
            "UI registró {} frames >16 ms (pico {} ms): revisar redraws pesados.",
            out.ui_jank_frames, out.max_ui_frame_ms
        ));
    }
    if out.product_insights.is_empty() {
        out.product_insights.push(
            "Telemetría activa: mide aceptación de diffs, fallos por herramienta, anomalías de quema y casos de regresión en evals.jsonl."
                .into(),
        );
    }

    out
}

/// Destila reglas concretas de estilo en `<project_root>/.cockpit/rules/style.md` a 0 tokens.
pub fn distill_style_profile(
    project_root: &Path,
    events: &[TelemetryEvent],
    evals: &[EvalCase],
) -> Result<String, String> {
    let mut accepted_hunks = 0u64;
    let mut rejected_hunks = 0u64;
    let mut large_rejects = 0u64;
    let mut undo_reasons: HashMap<String, usize> = HashMap::new();

    for ev in events {
        if let TelemetryEvent::DiffFeedback {
            accepted, hunks, ..
        } = ev
        {
            if *accepted {
                accepted_hunks += u64::from(*hunks);
            } else {
                rejected_hunks += u64::from(*hunks);
                if *hunks >= 4 {
                    large_rejects += 1;
                }
            }
        }
    }
    for case in evals {
        let err = case.error_summary.trim();
        if !err.is_empty() {
            let key: String = err.chars().take(64).collect();
            *undo_reasons.entry(key).or_insert(0) += 1;
        }
    }

    let total = accepted_hunks + rejected_hunks;
    let accept_pct = if total > 0 {
        (accepted_hunks as f64 / total as f64) * 100.0
    } else {
        100.0
    };

    let mut rules = Vec::<String>::new();
    if total == 0 && undo_reasons.is_empty() {
        rules.push(
            "- Keep edits minimal, surgical, and verified with targeted tests before finishing."
                .into(),
        );
    } else {
        rules.push(format!(
            "- Historical diff acceptance: {:.0}% ({accepted_hunks} accepted / {rejected_hunks} rejected hunks).",
            accept_pct
        ));
        if large_rejects >= 1 || accept_pct < 75.0 {
            rules.push("- Prefer small, surgical hunks (<=3 hunks per file); avoid unsolicited refactors or cosmetic rewrites.".into());
        }
        let mut sorted_reasons: Vec<(String, usize)> = undo_reasons.into_iter().collect();
        sorted_reasons.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (reason, cnt) in sorted_reasons.into_iter().take(3) {
            rules.push(format!(
                "- Avoid repeating rejected pattern ({cnt}x): {reason}"
            ));
        }
    }

    let md = format!(
        "# Learned Developer Style Profile (auto-distilled from DiffFeedback)\n\n{}\n",
        rules.join("\n")
    );
    let out_path = project_root
        .join(".cockpit")
        .join("rules")
        .join("style.md");
    crate::workspace_state::atomic_write_bytes(&out_path, md.as_bytes())?;
    Ok(md)
}

/// Variante que lee `telemetry.jsonl` y `evals.jsonl` desde disco antes de destilar `style.md`.
pub fn distill_style_profile_from_disk(project_root: &Path) -> Result<String, String> {
    let events = load_events();
    let evals = load_eval_cases();
    distill_style_profile(project_root, &events, &evals)
}
