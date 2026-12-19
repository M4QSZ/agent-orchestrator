//! Políticas del coordinador, estructurador determinista a costo cero y optimizador de prompts.

use std::path::PathBuf;

use orchestrator_core::{AgentKind, AgentLaunchSpec, PermissionProfile};

use crate::agent_runner;

use super::failover::is_engine_circuit_open;
use super::live_bench::detect_live_proxy_url;
use super::types::{
    OrchestrationTopology, PromptOptimizeLanguage, PromptOptimizeOutcome, clip_text,
};

/// Política de coordinación técnica con delegación consciente de niveles, paralelismo automático y cuotas.
pub fn coordinator_context() -> &'static str {
    "[Coordinator] Handle short single-focus tasks directly. When a prompt contains multiple distinct tasks (bullets, numbered items, 'and also'/'además'/'también', or multi-module scope), AUTOMATICALLY decompose into independent workstreams with disjoint file scopes and launch up to 5 parallel workers in the same turn via separate parallel cockpit_delegate_agent(task:'...', background:true) calls (1 worker per call; keep each task brief concise <1200 chars to avoid HTTP 400 tool-payload limits, and avoid packing multiple large briefs into one ops/tasks array), then wait with cockpit_tasks(action:'delegate_status', ids:[...], wait_secs:30). Subagent effort ladder (low -> max): low (read/lookup/simple) < medium (routine code/tests/default) < high (complex multi-file/debug/review) < xhigh/max (hard arch/concurrency only); omit effort for Auto unless a task clearly needs a specific tier. Use engine:'auto' for domain-optimal routing when unpinned. Honor requests to work alone. Never use opencode-go/* or groq/qwen3.8-27b. Include goal, exact paths and verification check in every task; use read_only:true for review."
}

/// Política simplificada para el Modo Simple sin exponer jerga técnica al usuario.
pub fn simple_coordinator_context() -> &'static str {
    "[Coordinator] Solve straightforward questions directly and reply in clear, natural language without unnecessary technical jargon. Use cockpit_delegate_agent when useful for independent work. Inherit the selected model and effort unless the user explicitly specifies another. Honor requests to work alone. NEVER use opencode-go/* or groq/qwen3.8-27b."
}

pub fn build_prompt_optimizer_instruction(raw: &str, lang: PromptOptimizeLanguage) -> String {
    let trimmed = raw.trim();
    match lang {
        PromptOptimizeLanguage::KeepOriginal => format!(
            "Rewrite the user's prompt into a compact, unambiguous, token-efficient structure using ONLY applicable sections:\n\
             GOAL: <clear objective>\n\
             FILES: <exact paths/symbols if mentioned>\n\
             CONSTRAINTS: <hard rules if mentioned>\n\
             VERIFY: <tests/checks if mentioned>\n\n\
             Rules:\n\
             - Keep the SAME language as the user prompt.\n\
             - Preserve ALL file paths, code identifiers, error messages, numbers, and literal strings VERBATIM.\n\
             - Remove filler words and repetition without dropping any requirement.\n\
             - Do NOT call tools, do NOT explain, output ONLY the rewritten prompt.\n\n\
             <USER_PROMPT>\n{trimmed}\n</USER_PROMPT>"
        ),
        PromptOptimizeLanguage::English => format!(
            "Rewrite and translate the user's prompt into compact, unambiguous technical English (fewer BPE tokens) using ONLY applicable sections:\n\
             GOAL: <clear objective in concise technical English>\n\
             FILES: <exact paths/symbols if mentioned>\n\
             CONSTRAINTS: <hard rules if mentioned>\n\
             VERIFY: <tests/checks if mentioned>\n\n\
             Rules:\n\
             - Translate instructions/prose to concise technical English.\n\
             - Preserve ALL file paths, code identifiers, error messages, numbers, and quoted UI/literal strings VERBATIM (do NOT translate quoted UI labels or code).\n\
             - Remove filler words and repetition without dropping any requirement.\n\
             - Do NOT call tools, do NOT explain, output ONLY the rewritten prompt.\n\n\
             <USER_PROMPT>\n{trimmed}\n</USER_PROMPT>"
        ),
    }
}

pub fn clean_ai_optimized_prompt(raw: &str) -> String {
    let mut text = raw.trim().to_string();
    if text.starts_with("```") {
        if let Some(first_nl) = text.find('\n') {
            text = text[first_nl + 1..].to_string();
        }
        if let Some(end_fence) = text.rfind("```") {
            text = text[..end_fence].to_string();
        }
        text = text.trim().to_string();
    }
    if let Some(idx) = text.find("GOAL:")
        && idx > 0
        && idx <= 120
    {
        let prefix = text[..idx].trim();
        if !prefix.contains('\n') && prefix.ends_with(':') {
            text = text[idx..].trim().to_string();
        }
    }
    text
}

/// Optimizador opcional de prompts con IA que prioriza modelos gratis `$0` y cae en modelos rápidos.
pub fn optimize_prompt_with_ai(
    raw: &str,
    lang: PromptOptimizeLanguage,
    cwd: PathBuf,
    proxy_url: Option<String>,
) -> Result<PromptOptimizeOutcome, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Prompt vacío".into());
    }
    let instruction = build_prompt_optimizer_instruction(trimmed, lang);
    let proxy = proxy_url.or_else(detect_live_proxy_url);
    let disc = crate::models::load_discovered_models();
    let live_or = |kind: AgentKind, fallback: &str| -> String {
        crate::models::resolve_live_engine_model(kind, &disc, true)
            .unwrap_or_else(|| fallback.to_string())
    };
    let oc_fast = live_or(AgentKind::OpenCode, "opencode/deepseek-v4.1-flash-free");
    let agy_fast = live_or(AgentKind::Antigravity, "gemini-4-hydrogen-medium");
    let claude_fast = live_or(AgentKind::ClaudeCode, "claude-haiku-5-5");
    let codex_fast = live_or(AgentKind::CodexCli, "gpt-6-luna");
    let mut candidates: Vec<(AgentKind, String, String)> = vec![(
        AgentKind::OpenCode,
        oc_fast.clone(),
        format!("{oc_fast} ($0)"),
    )];
    if oc_fast != "opencode/big-pickle"
        && (!crate::models::has_authoritative_discovery(AgentKind::OpenCode, &disc)
            || disc.iter().any(|m| m.kind == AgentKind::OpenCode && m.id == "opencode/big-pickle"))
    {
        candidates.push((
            AgentKind::OpenCode,
            "opencode/big-pickle".to_string(),
            "Big Pickle ($0)".to_string(),
        ));
    }
    candidates.extend([
        (AgentKind::Antigravity, agy_fast.clone(), agy_fast),
        (AgentKind::ClaudeCode, claude_fast.clone(), claude_fast),
        (AgentKind::CodexCli, codex_fast.clone(), codex_fast),
    ]);

    let mut attempts = 0usize;
    let mut last_err = String::from("No hay CLI rápido disponible para optimizar el prompt");
    for (kind, model_id, label) in candidates {
        if attempts >= 2 {
            break;
        }
        if is_engine_circuit_open(kind) {
            continue;
        }
        let mut spec = AgentLaunchSpec::new(kind, instruction.clone(), cwd.clone());
        spec.model = Some(model_id);
        spec.effort = Some("low".to_string());
        spec.permission_profile = PermissionProfile::SafeReadOnly;
        spec.lean_mcp = true;
        spec.pc_control = false;
        spec.proxy_url = proxy.clone();
        attempts += 1;

        match agent_runner::run_delegated_subagent(spec, 25) {
            Ok(res) if res.exit_code == Some(0) => {
                let cleaned = clean_ai_optimized_prompt(&res.output);
                if !cleaned.is_empty() {
                    return Ok(PromptOptimizeOutcome {
                        original_est_tokens: trimmed.len().div_ceil(3),
                        optimized_est_tokens: cleaned.len().div_ceil(3),
                        optimized: cleaned,
                        model_label: label.to_string(),
                    });
                }
                last_err = format!("{label} devolvió respuesta vacía");
            }
            Ok(res) => {
                last_err = format!(
                    "{label} falló (exit {:?}): {}",
                    res.exit_code,
                    clip_text(res.output.trim(), 90)
                );
            }
            Err(e) => {
                last_err = format!("{label}: {e}");
            }
        }
    }
    Err(last_err)
}

/// Detecta si un prompt contiene múltiples tareas independientes/paraleizables y estima
/// cuántos workstreams paralelos (1..=5) conviene lanzar.
pub fn detect_multi_task_signals(prompt: &str) -> (bool, usize) {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return (false, 1);
    }
    let low = trimmed.to_ascii_lowercase();
    let parallel_signals = [
        "en paralelo",
        "in parallel",
        "subagentes",
        "subagents",
        "múltiples módulos",
        "multiples modulos",
        "multiple modules",
        "fan out",
        "fases independientes",
        "independent tasks",
        "tareas independientes",
        "audita y construye",
        "al mismo tiempo",
        "at the same time",
        "frontend y backend",
        "frontend and backend",
        "ui y runtime",
        "ui and runtime",
        "core y ui",
        "core and ui",
        "api y ui",
        "api and ui",
    ];
    let has_parallel_signal = parallel_signals.iter().any(|s| low.contains(s));

    let list_items = trimmed
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            let is_bullet = t.starts_with("- ") || t.starts_with("* ") || t.starts_with("• ");
            let is_numbered = {
                let bytes = t.as_bytes();
                let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
                digits >= 1
                    && digits <= 2
                    && bytes
                        .get(digits)
                        .is_some_and(|b| matches!(*b, b'.' | b')'))
                    && bytes.get(digits + 1).is_some_and(|b| *b == b' ')
            };
            let content_len = t.chars().count();
            (is_bullet || is_numbered) && content_len >= 10
        })
        .count();

    let multi_conjunctions = [
        " and also ",
        ", and also ",
        " in addition",
        " además ",
        " ademas ",
        " también ",
        " tambien ",
        " por otro lado ",
    ];
    let action_verbs = [
        "fix", "arregl", "implement", "crea", "create", "build", "construy", "add ", "añad",
        "anad", "agreg", "refactor", "migra", "migrate", "update", "actualiz", "edit", "cambia",
        "change", "write", "escrib", "remove", "elimin", "delete", "borra", "test", "audit",
        "optimiz", "reemplaz", "replace",
    ];
    let is_pure_question = trimmed.ends_with('?')
        && !action_verbs.iter().any(|v| low.contains(v));
    let has_multi_conjunction = !is_pure_question
        && multi_conjunctions.iter().any(|c| low.contains(c))
        && trimmed.chars().count() >= 55
        && action_verbs.iter().any(|v| low.contains(v));

    let distinct_scopes = [
        "crates/ui",
        "crates/runtime",
        "crates/core",
        "frontend/",
        "backend/",
        "client/",
        "server/",
        "tests/",
    ]
    .iter()
    .filter(|scope| low.contains(**scope))
    .count();

    if list_items >= 2 {
        return (true, list_items.clamp(2, 5));
    }
    if has_parallel_signal || distinct_scopes >= 2 || has_multi_conjunction {
        return (true, distinct_scopes.max(2).min(5));
    }
    (false, 1)
}

/// Decide si una tarea debe mantenerse en agente único o paralelizarse con coordinador central.
pub fn recommend_topology(prompt: &str) -> OrchestrationTopology {
    let (is_multi, _) = detect_multi_task_signals(prompt);
    if is_multi {
        OrchestrationTopology::CentralizedMultiAgent
    } else {
        OrchestrationTopology::SingleAgent
    }
}

/// Construye un prompt de revisión ciega (`GOAL + GIT_DIFF + TEST_OUTPUT`) sin sesgo del autor.
pub fn build_blind_diff_review_prompt(goal: &str, git_diff: &str, test_output: &str) -> String {
    let g: String = goal.trim().chars().take(400).collect();
    let d: String = git_diff.trim().chars().take(6_000).collect();
    let t: String = test_output.trim().chars().take(2_000).collect();
    format!(
        "BLIND DIFF AUDIT (author rationale intentionally omitted to prevent conformity bias).\n\
         Inspect ONLY the objective goal, diff, and test output below. Report concrete bugs, regressions, edge cases, or security defects; if clean, reply `PASS`.\n\n\
         GOAL:\n{g}\n\n\
         GIT_DIFF:\n```diff\n{d}\n```\n\n\
         TEST_OUTPUT:\n```text\n{t}\n```"
    )
}
