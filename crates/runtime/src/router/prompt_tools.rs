//! Políticas del coordinador, estructurador determinista a costo cero y optimizador de prompts.

use std::path::PathBuf;

use orchestrator_core::{AgentKind, AgentLaunchSpec, PermissionProfile};

use crate::agent_runner;

use super::failover::is_engine_circuit_open;
use super::live_bench::detect_live_proxy_url;
use super::types::{
    OrchestrationTopology, PromptOptimizeLanguage, PromptOptimizeOutcome, clip_text,
};

/// Política de coordinación técnica con delegación consciente de niveles y cuotas.
pub fn coordinator_context() -> &'static str {
    "[Coordinator] Solve short tasks directly. Delegate via cockpit_delegate_agent(engine:auto) using verified Nov-2026 tiers: Read/Search/Summary($0)->DeepSeek V4.1 Flash Free / 3.8 Flash (NEVER for complex code or 3D); Daily Code/Build->GPT-6.2 Sol -> Gemini 4 Neon -> Sonnet 5.5 -> Hydrogen; Audit/Review/Polish->Gemini 4 Neon -> Opus 5.5 -> GPT-6.2 Sol -> Sonnet 5.5; Hard Arch/3D/Blender/Roblox->Opus 5.5 -> GPT-6.2 Astra -> Neon -> Argon; Vision/UI->GPT-6.1 Terra -> Neon -> Sonnet 5.5. NEVER use opencode-go/* or groq/qwen3.8-27b. Explicit model wins. Pass goal, paths, verify. Use read_only for inspection, lean:false when external bridges needed. Max 3 parallel, disjoint files. Use background:true for heavy edits/3D/builds (>120s) + poll via cockpit_tasks(action:'delegate_status'). Multi-chat & RAM offload: use cockpit_offload(action:'chats'|'watch'|'dispatch'|'status') to monitor other local/remote chats and move extra/heavy chats to a paired PC when RAM>=72% or Modo Juego is ON."
}

/// Política simplificada para el Modo Simple sin exponer jerga técnica al usuario.
pub fn simple_coordinator_context() -> &'static str {
    "[Coordinator] Solve straightforward questions directly and reply in clear, natural language without unnecessary technical jargon. When a task benefits from another connected model (research, long reading, visual review, writing polish, or parallel checks), automatically delegate via cockpit_delegate_agent(engine:auto) so the best available AI handles that piece. NEVER use opencode-go/* or groq/qwen3.8-27b."
}

/// Estructurador determinista a costo cero (`GOAL / FILES / CONSTRAINTS / VERIFY`), idempotente.
pub fn structure_prompt_zero_cost(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("GOAL:") {
        return trimmed.to_string();
    }

    let mut files: Vec<String> = Vec::new();
    let mut constraints: Vec<String> = Vec::new();
    let mut verify_hints: Vec<String> = Vec::new();

    for token in trimmed.split_whitespace() {
        let clean = token.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | ':'
            )
        });
        let looks_like_path = (clean.contains('/') || clean.contains('\\'))
            && !clean.starts_with("http://")
            && !clean.starts_with("https://")
            && clean.len() >= 4
            || [
                ".rs", ".ts", ".tsx", ".js", ".py", ".toml", ".json", ".md", ".kt", ".lua",
            ]
            .iter()
            .any(|ext| clean.ends_with(ext) && clean.len() > ext.len() + 1);
        if looks_like_path && !files.iter().any(|f| f == clean) {
            files.push(clean.to_string());
        }
    }

    for sentence in trimmed
        .split(['\n', '.'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let low = sentence.to_ascii_lowercase();
        if low.contains("no tocar")
            || low.contains("sin romper")
            || low.contains("no modificar")
            || low.contains("sin dependencias")
            || low.contains("don't ")
            || low.contains("do not ")
            || low.contains("avoid ")
            || low.contains("respetar ")
        {
            constraints.push(sentence.to_string());
        }
        if low.contains("cargo test")
            || low.contains("cargo check")
            || low.contains("verificar")
            || low.contains("verify")
            || low.contains("test")
            || low.contains("compil")
        {
            verify_hints.push(sentence.to_string());
        }
    }

    let mut out = format!("GOAL: {trimmed}");
    if !files.is_empty() {
        out.push_str(&format!("\nFILES: {}", files.join(", ")));
    }
    if !constraints.is_empty() {
        out.push_str(&format!("\nCONSTRAINTS: {}", constraints.join("; ")));
    }
    if !verify_hints.is_empty() {
        out.push_str(&format!("\nVERIFY: {}", verify_hints.join("; ")));
    }
    out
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
    let candidates: &[(AgentKind, &str, &str)] = &[
        (
            AgentKind::OpenCode,
            "opencode/deepseek-v4.1-flash-free",
            "DeepSeek V4.1 Flash ($0)",
        ),
        (AgentKind::OpenCode, "opencode/big-pickle", "Big Pickle ($0)"),
        (
            AgentKind::Antigravity,
            "gemini-3.8-flash-medium",
            "Gemini 3.8 Flash",
        ),
        (AgentKind::ClaudeCode, "claude-haiku-5-5", "Claude Haiku 5.5"),
        (AgentKind::CodexCli, "gpt-6-luna", "GPT-6 Luna"),
    ];

    let mut attempts = 0usize;
    let mut last_err = String::from("No hay CLI rápido disponible para optimizar el prompt");
    for &(kind, model_id, label) in candidates {
        if attempts >= 2 {
            break;
        }
        if is_engine_circuit_open(kind) {
            continue;
        }
        let mut spec = AgentLaunchSpec::new(kind, instruction.clone(), cwd.clone());
        spec.model = Some(model_id.to_string());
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

/// Decide si una tarea debe mantenerse en agente único o paralelizarse con coordinador central.
pub fn recommend_topology(prompt: &str) -> OrchestrationTopology {
    let low = prompt.to_ascii_lowercase();
    let parallel_signals = [
        "en paralelo",
        "in parallel",
        "subagentes",
        "subagents",
        "múltiples módulos",
        "multiple modules",
        "fan out",
        "fases independientes",
        "independent tasks",
        "audita y construye",
    ];
    let has_parallel_signal = parallel_signals.iter().any(|s| low.contains(s));
    let bullet_items = prompt
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            t.starts_with("- ")
                || t.starts_with("* ")
                || t.starts_with("1.")
                || t.starts_with("2.")
        })
        .count();
    if has_parallel_signal || bullet_items >= 4 {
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
