//! Ejecutor de micro-benchmarks reales (`run_live_benchmark_suite`) y detección de proxy local.

use std::path::PathBuf;
use std::time::Instant;

use orchestrator_core::{AgentKind, AgentLaunchSpec, PermissionProfile};

use crate::agent_runner;

use super::benchmarks::{load_benchmarks, model_key, record_turn_observation, save_benchmarks};
use super::types::{BenchmarkRunOutcome, clip_text};

/// Detecta proxy HTTP local activo (p. ej. Proton VPN `127.0.0.1:18080`) o `HTTPS_PROXY`/`HTTP_PROXY`.
pub fn detect_live_proxy_url() -> Option<String> {
    if let Ok(v) = std::env::var("HTTPS_PROXY").or_else(|_| std::env::var("HTTP_PROXY"))
        && !v.trim().is_empty()
    {
        return Some(v);
    }
    let addr: std::net::SocketAddr = (std::net::Ipv4Addr::LOCALHOST, 18080).into();
    if std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(45)).is_ok() {
        return Some(format!("http://{addr}"));
    }
    None
}

/// Ejecuta una suite real estandarizada de micro-benchmarks sobre `(AgentKind, model_id, label)`
/// y guarda latencia, tokens y tasa de acierto en `benchmarks.json`.
pub fn run_live_benchmark_suite(
    targets: Vec<(AgentKind, String, String)>,
    cwd: PathBuf,
    timeout_secs: u64,
    proxy_url: Option<String>,
) -> Vec<BenchmarkRunOutcome> {
    let prompt = "Responde EXACTAMENTE en 2 líneas sin markdown ni backticks:\nLínea 1: RESULTADO: <número>\nLínea 2: por qué `[1, 2, 3].windows(5).count()` en Rust devuelve ese número (<=12 palabras).";
    let proxy = proxy_url.or_else(detect_live_proxy_url);
    let mut store = load_benchmarks();
    let mut outcomes = Vec::with_capacity(targets.len());

    for (kind, model_id, label) in targets {
        let mut spec = AgentLaunchSpec::new(kind, prompt.to_string(), cwd.clone());
        if !model_id.is_empty() {
            spec.model = Some(model_id.clone());
        }
        spec.permission_profile = PermissionProfile::SafeReadOnly;
        spec.pc_control = false;
        spec.proxy_url = proxy.clone();

        let started = Instant::now();
        match agent_runner::run_delegated_subagent(spec, timeout_secs) {
            Ok(res) => {
                let elapsed = started.elapsed().as_millis() as u64;
                let total_tok = res.input_tokens + res.output_tokens;
                let clean = res.output.trim().to_string();
                let lower = clean.to_ascii_lowercase();
                let ok_exit = res.exit_code == Some(0);
                let lines: Vec<&str> = clean
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect();
                let line1_exact = lines
                    .first()
                    .is_some_and(|l| l.eq_ignore_ascii_case("RESULTADO: 0"));
                let exact_answer = ok_exit
                    && !lower.is_empty()
                    && (line1_exact || lower.contains("resultado: 0") || lower.starts_with('0'))
                    && (lower.contains("exceed")
                        || lower.contains("greater")
                        || lower.contains("larger")
                        || lower.contains("shorter")
                        || lower.contains("mayor")
                        || lower.contains("menor")
                        || lower.contains("corto")
                        || lower.contains("corta")
                        || lower.contains("smaller")
                        || lower.contains("empty")
                        || lower.contains("vacío")
                        || lower.contains("vacio")
                        || lower.contains("no window")
                        || lower.contains("sin ventana")
                        || lower.contains("que 5")
                        || lower.contains("than 5"));
                let strict_2_lines = line1_exact && lines.len() == 2;
                let no_md_and_concise = !clean.contains('`')
                    && !clean.contains("**")
                    && lines
                        .get(1)
                        .is_some_and(|l| l.split_whitespace().count() <= 14);
                let score_pct: f32 = if !ok_exit || lower.is_empty() {
                    0.0
                } else {
                    (if exact_answer { 40.0 } else { 0.0 })
                        + (if strict_2_lines { 30.0 } else { 0.0 })
                        + (if no_md_and_concise { 30.0 } else { 0.0 })
                };
                let correct = exact_answer && score_pct >= 70.0;
                let err_opt = match (ok_exit, exact_answer, strict_2_lines, no_md_and_concise) {
                    (false, _, _, _) => {
                        Some(format!("exit {:?}: {}", res.exit_code, clip_text(&clean, 80)))
                    }
                    (true, false, _, _) => Some("Falló la respuesta técnica (esperado 0)".into()),
                    (true, true, false, _) => {
                        Some("Acertó código pero desobedeció formato exacto de 2 líneas".into())
                    }
                    (true, true, true, false) => {
                        Some("Acertó código pero usó markdown o se pasó de 12 palabras".into())
                    }
                    (true, true, true, true) => None,
                };
                record_turn_observation(
                    &mut store,
                    kind,
                    &model_id,
                    &label,
                    elapsed,
                    total_tok,
                    correct,
                    err_opt.clone(),
                );
                let preview: String = clean.chars().take(110).collect();
                outcomes.push(BenchmarkRunOutcome {
                    key: model_key(kind, &model_id),
                    engine: kind.display_name().to_string(),
                    model_id,
                    label,
                    latency_ms: elapsed,
                    total_tokens: total_tok,
                    passed: correct,
                    score_pct,
                    preview,
                    error: err_opt,
                });
            }
            Err(e) => {
                let elapsed = started.elapsed().as_millis() as u64;
                let err_str = e.to_string();
                record_turn_observation(
                    &mut store,
                    kind,
                    &model_id,
                    &label,
                    elapsed,
                    0,
                    false,
                    Some(err_str.clone()),
                );
                outcomes.push(BenchmarkRunOutcome {
                    key: model_key(kind, &model_id),
                    engine: kind.display_name().to_string(),
                    model_id,
                    label,
                    latency_ms: elapsed,
                    total_tokens: 0,
                    passed: false,
                    score_pct: 0.0,
                    preview: String::new(),
                    error: Some(err_str),
                });
            }
        }
    }

    let _ = save_benchmarks(&store);
    outcomes
}
