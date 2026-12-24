//! Agregación de uso por periodo, ahorro por suscripción/caché y consejos automáticos.

use super::pricing::{estimate_api_cost_usd, estimate_cache_saved_usd, is_free_model_label};
use super::types::{
    PersistedModelUsage, UsageCategoryRow, UsageEvent, UsagePeriod, UsagePeriodModelRow,
    UsagePeriodSummary, UsageProjectRow,
};

/// OpenAI/Codex incluye `cached_input_tokens` dentro de `input_tokens`; restar caché evita doble conteo.
fn effective_non_cached_input(model_key: &str, input: u64, cache: u64) -> u64 {
    let lower = model_key.to_ascii_lowercase();
    if lower.starts_with("codex") || lower.contains("gpt-") {
        input.saturating_sub(cache.min(input))
    } else {
        input
    }
}

/// Agrega costo equivalente API, ahorro de suscripción, desglose por modelo/proyecto/categoría
/// y recomendaciones accionables para la ventana solicitada (`Hour`, `Day`, `Month`, `Year`, `All`).
pub fn summarize_usage_period(
    events: &[UsageEvent],
    fallback_totals: &std::collections::HashMap<String, PersistedModelUsage>,
    period: UsagePeriod,
    now_utc: i64,
    monthly_plans_usd: f64,
) -> UsagePeriodSummary {
    let cutoff = period.cutoff_utc(now_utc);
    let mut by_model_map: std::collections::HashMap<String, UsagePeriodModelRow> =
        std::collections::HashMap::new();
    let mut by_project_map: std::collections::HashMap<String, UsageProjectRow> =
        std::collections::HashMap::new();
    let mut by_category_map: std::collections::HashMap<String, UsageCategoryRow> =
        std::collections::HashMap::new();
    let mut latencies: Vec<u64> = Vec::new();
    let mut prev_cache_by_model: std::collections::HashMap<String, f32> =
        std::collections::HashMap::new();
    let mut summary = UsagePeriodSummary::default();

    let filtered: Vec<&UsageEvent> = events
        .iter()
        .filter(|ev| cutoff.is_none_or(|c| ev.ts_utc >= c))
        .collect();

    if !filtered.is_empty() {
        for ev in &filtered {
            let eff_in = effective_non_cached_input(&ev.model_key, ev.input, ev.cache);
            let tok = eff_in.saturating_add(ev.output).saturating_add(ev.cache);
            summary.input_tokens += eff_in;
            summary.output_tokens += ev.output;
            summary.cache_tokens += ev.cache;
            summary.total_tokens += tok;
            summary.turns += 1;
            if ev.succeeded && !ev.undone {
                summary.accepted_turns += 1;
            }
            if ev.undone {
                summary.undone_turns += 1;
            }
            if ev.steered {
                summary.steered_turns += 1;
            }
            if ev.is_free {
                summary.free_turns += 1;
            }
            if ev.latency_ms > 0 {
                latencies.push(ev.latency_ms);
            }
            let total_in = eff_in.saturating_add(ev.cache);
            if total_in >= 10_000 {
                let ratio = (ev.cache as f32 / total_in.max(1) as f32) * 100.0;
                if let Some(&prev) = prev_cache_by_model.get(&ev.model_key)
                    && prev >= 55.0
                    && ratio <= 15.0
                {
                    summary.cache_drop_alert = true;
                }
                prev_cache_by_model.insert(ev.model_key.clone(), ratio);
            }
            let cost = if ev.api_cost_usd > 0.0 {
                ev.api_cost_usd
            } else {
                estimate_api_cost_usd(&ev.model_key, ev.input, ev.output, ev.cache)
            };
            summary.api_equivalent_usd += cost;
            summary.cache_saved_usd += estimate_cache_saved_usd(&ev.model_key, ev.cache);
            let row = by_model_map
                .entry(ev.model_key.clone())
                .or_insert_with(|| UsagePeriodModelRow {
                    model_key: ev.model_key.clone(),
                    input: 0,
                    output: 0,
                    cache: 0,
                    thinking: 0,
                    tokens: 0,
                    turns: 0,
                    api_cost_usd: 0.0,
                    is_free: ev.is_free,
                });
            row.input += eff_in;
            row.output += ev.output;
            row.cache += ev.cache;
            row.thinking += ev.thinking;
            row.tokens += tok;
            row.turns += 1;
            row.api_cost_usd += cost;

            if let Some(proj) = ev
                .project
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                let prow = by_project_map
                    .entry(proj.to_string())
                    .or_insert_with(|| UsageProjectRow {
                        project: proj.to_string(),
                        tokens: 0,
                        turns: 0,
                        api_cost_usd: 0.0,
                    });
                prow.tokens += tok;
                prow.turns += 1;
                prow.api_cost_usd += cost;
            }
            if let Some(cat) = ev
                .task_category
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
            {
                let crow = by_category_map
                    .entry(cat.to_string())
                    .or_insert_with(|| UsageCategoryRow {
                        category: cat.to_string(),
                        tokens: 0,
                        turns: 0,
                        api_cost_usd: 0.0,
                    });
                crow.tokens += tok;
                crow.turns += 1;
                crow.api_cost_usd += cost;
            }
        }
    }

    // Para `UsagePeriod::All` reconciliar totales históricos previos a `usage_events.jsonl`.
    if period == UsagePeriod::All && !fallback_totals.is_empty() {
        let mut ev_by_model: std::collections::HashMap<String, (u64, u64, u64, u64, u32)> =
            std::collections::HashMap::new();
        for ev in &filtered {
            let e = ev_by_model.entry(ev.model_key.clone()).or_default();
            e.0 += ev.input;
            e.1 += ev.output;
            e.2 += ev.cache;
            e.3 += ev.thinking;
            e.4 += 1;
        }
        for (model_key, u) in fallback_totals {
            let (ev_in, ev_out, ev_cache, ev_thinking, ev_turns) =
                ev_by_model.get(model_key).copied().unwrap_or_default();
            let add_in_raw = u.input.saturating_sub(ev_in);
            let add_out = u.output.saturating_sub(ev_out);
            let add_cache = u.cache.saturating_sub(ev_cache);
            let add_thinking = u.thinking.saturating_sub(ev_thinking);
            let add_turns = u.turns.saturating_sub(ev_turns);
            let add_in = effective_non_cached_input(model_key, add_in_raw, add_cache);
            let add_tok = add_in.saturating_add(add_out).saturating_add(add_cache);
            if add_tok == 0 && add_turns == 0 {
                continue;
            }
            summary.used_legacy_fallback = true;
            let is_free = is_free_model_label(model_key);
            let add_cost = estimate_api_cost_usd(model_key, add_in_raw, add_out, add_cache);
            let add_cache_saved = estimate_cache_saved_usd(model_key, add_cache);
            summary.input_tokens += add_in;
            summary.output_tokens += add_out;
            summary.cache_tokens += add_cache;
            summary.total_tokens += add_tok;
            summary.turns += add_turns;
            summary.accepted_turns += add_turns;
            if is_free {
                summary.free_turns += add_turns;
            }
            summary.api_equivalent_usd += add_cost;
            summary.cache_saved_usd += add_cache_saved;
            let row = by_model_map
                .entry(model_key.clone())
                .or_insert_with(|| UsagePeriodModelRow {
                    model_key: model_key.clone(),
                    input: 0,
                    output: 0,
                    cache: 0,
                    thinking: 0,
                    tokens: 0,
                    turns: 0,
                    api_cost_usd: 0.0,
                    is_free,
                });
            row.input += add_in;
            row.output += add_out;
            row.cache += add_cache;
            row.thinking += add_thinking;
            row.tokens += add_tok;
            row.turns += add_turns;
            row.api_cost_usd += add_cost;
        }
    }

    let mut rows: Vec<UsagePeriodModelRow> = by_model_map.into_values().collect();
    rows.sort_by(|a, b| {
        b.api_cost_usd
            .total_cmp(&a.api_cost_usd)
            .then_with(|| b.tokens.cmp(&a.tokens))
    });
    let mut proj_rows: Vec<UsageProjectRow> = by_project_map.into_values().collect();
    proj_rows.sort_by(|a, b| {
        b.api_cost_usd
            .total_cmp(&a.api_cost_usd)
            .then_with(|| b.tokens.cmp(&a.tokens))
    });
    let mut cat_rows: Vec<UsageCategoryRow> = by_category_map.into_values().collect();
    cat_rows.sort_by(|a, b| {
        b.api_cost_usd
            .total_cmp(&a.api_cost_usd)
            .then_with(|| b.tokens.cmp(&a.tokens))
    });

    if !latencies.is_empty() {
        latencies.sort_unstable();
        let n = latencies.len();
        summary.p50_latency_ms = latencies[n / 2];
        summary.p95_latency_ms = latencies[((n * 95) / 100).min(n - 1)];
    }

    let denom_in = (summary.input_tokens + summary.cache_tokens).max(1) as f32;
    summary.cache_hit_pct = ((summary.cache_tokens as f32 / denom_in) * 100.0).clamp(0.0, 100.0);
    if summary.cache_hit_pct >= 70.0 {
        summary.cache_drop_alert = false;
    }
    summary.prorated_sub_usd = period.prorated_plan_cost(monthly_plans_usd);
    summary.saved_usd = (summary.api_equivalent_usd - summary.prorated_sub_usd).max(0.0);
    summary.roi_multiplier = if summary.prorated_sub_usd > 0.001 {
        summary.api_equivalent_usd / summary.prorated_sub_usd
    } else {
        0.0
    };
    summary.cost_per_accepted_usd = if summary.accepted_turns > 0 {
        summary.api_equivalent_usd / f64::from(summary.accepted_turns)
    } else {
        summary.api_equivalent_usd
    };
    summary.pass_at_1_pct = if summary.turns > 0 {
        (summary.accepted_turns as f32 / summary.turns as f32) * 100.0
    } else {
        100.0
    };
    if summary.cache_drop_alert {
        summary.improvement_tips.push(
            "⚠️ Caída silenciosa de caché detectada (>55% -> <15%): evita reiniciar sesión o cambiar herramientas a mitad de un hilo."
                .into(),
        );
    }
    summary.by_project = proj_rows;
    summary.by_category = cat_rows;

    if summary.turns > 0 {
        if summary.cache_hit_pct < 35.0 && summary.input_tokens > 20_000 {
            summary.improvement_tips.push(format!(
                "Caché baja ({:.0}%): evita cambiar de motor en medio del mismo chat para aprovechar descuentos de 90–95%.",
                summary.cache_hit_pct
            ));
        } else if summary.cache_hit_pct >= 55.0 {
            summary.improvement_tips.push(format!(
                "Buen aprovechamiento de caché ({:.0}%): estás ahorrando fuertemente en tokens de entrada.",
                summary.cache_hit_pct
            ));
        }
        let free_pct = (summary.free_turns as f32 / summary.turns as f32) * 100.0;
        if free_pct < 15.0 && summary.turns >= 5 {
            summary.improvement_tips.push(format!(
                "Solo {:.0}% de turnos en $0: delega lecturas, búsquedas y resúmenes a DeepSeek V4.1 Flash Free para estirar cuotas Pro/Plus.",
                free_pct
            ));
        }
        let heavy_cost: f64 = rows
            .iter()
            .filter(|r| {
                let low = r.model_key.to_ascii_lowercase();
                low.contains("opus") || low.contains("astra")
            })
            .map(|r| r.api_cost_usd)
            .sum();
        if summary.api_equivalent_usd > 0.5 && (heavy_cost / summary.api_equivalent_usd) > 0.55 {
            summary.improvement_tips.push(
                "Más del 55% del valor API está en Opus/Astra: mueve código diario a GPT-6.2 Sol o Gemini 4 Neon (Valor S+)."
                    .into(),
            );
        }
        if summary.api_equivalent_usd > summary.prorated_sub_usd * 1.5 {
            summary.improvement_tips.push(format!(
                "Tus suscripciones + Cockpit ya rinden {:.1}x su costo en este periodo (${:.2} API vs ${:.2} plan).",
                summary.api_equivalent_usd / summary.prorated_sub_usd.max(0.01),
                summary.api_equivalent_usd,
                summary.prorated_sub_usd
            ));
        }
    } else {
        summary.improvement_tips.push(
            "Aún sin turnos registrados en este periodo. En cuanto ejecutes turnos, aquí verás gasto API, ahorro y mejoras."
                .into(),
        );
    }

    summary.by_model = rows;
    summary
}
