//! Heurísticas de abstención previa a edición, esfuerzo dinámico por turno y punto de equilibrio de handoff.

use super::types::{AbstentionVerdict, DynamicEffortBudget, EffortMode, HandoffEstimate};

/// Evalúa si un prompt corto es demasiado ambiguo para editar sin preguntar antes.
pub fn evaluate_abstention(prompt: &str, has_images: bool) -> AbstentionVerdict {
    if has_images {
        return AbstentionVerdict::Proceed;
    }
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return AbstentionVerdict::Proceed;
    }
    let low = trimmed.to_ascii_lowercase();
    let words: Vec<&str> = low.split_whitespace().collect();
    if words.len() > 14 {
        return AbstentionVerdict::Proceed;
    }
    let has_concrete_anchor = trimmed.contains('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('`')
        || trimmed.contains("::")
        || trimmed.contains('#')
        || low.contains("git ")
        || low.contains("push")
        || low.contains("status")
        || low.contains("test")
        || low.contains("build")
        || low.contains("compila");
    if has_concrete_anchor {
        return AbstentionVerdict::Proceed;
    }
    let vague_edit_verbs = [
        "arregla",
        "arreglalo",
        "arréglalo",
        "fix it",
        "fix this",
        "cambialo",
        "cámbialo",
        "mejoralo",
        "mejóralo",
        "refactoriza",
        "refactor it",
        "hazlo mejor",
        "no funciona",
        "falla",
        "it broke",
    ];
    let is_vague_edit = vague_edit_verbs.iter().any(|v| low.contains(v));
    if is_vague_edit && words.len() <= 8 {
        return AbstentionVerdict::Abstain {
            reason: "Prompt ambiguo sin archivo, símbolo ni error concreto.".into(),
            question: "¿Qué archivo/pantalla concreta quieres modificar y cuál es el error o resultado esperado?".into(),
        };
    }
    AbstentionVerdict::Proceed
}

/// Calcula dinámicamente el esfuerzo de razonamiento y el techo de pasos por turno.
pub fn recommend_dynamic_effort(
    prompt: &str,
    has_images: bool,
    recent_failures: u8,
) -> DynamicEffortBudget {
    let low = prompt.trim().to_ascii_lowercase();
    let words = low.split_whitespace().count();

    if recent_failures >= 2 {
        return DynamicEffortBudget {
            effort: "high",
            mode: EffortMode::HeroCall,
            max_tool_steps: 18,
            rationale: "Recuperación tras fallos consecutivos: subir razonamiento (HeroCall).",
        };
    }

    let trivial_signals = [
        "git status",
        "haz push",
        "push",
        "commit",
        "resumen",
        "resume",
        "hola",
        "status",
        "cuota",
        "traduce",
        "typo",
        "renombra",
    ];
    let complex_signals = [
        "arquitectura",
        "architecture",
        "refactor",
        "deadlock",
        "race condition",
        "memory leak",
        "migración",
        "migration",
        "blender",
        "roblox",
        "shader",
        "gpui",
        "en paralelo",
        "seguridad",
        "audit",
    ];

    if complex_signals.iter().any(|k| low.contains(k)) || words >= 65 {
        return DynamicEffortBudget {
            effort: "high",
            mode: EffortMode::HeroCall,
            max_tool_steps: 20,
            rationale: "Tarea compleja/arquitectónica: activar presupuesto alto (HeroCall).",
        };
    }
    if !has_images && words <= 14 && trivial_signals.iter().any(|k| low.contains(k)) {
        return DynamicEffortBudget {
            effort: "low",
            mode: EffortMode::ShortAnswer,
            max_tool_steps: 4,
            rationale: "Turno simple/directo: bajar thinking effort (ShortAnswer, -35% tokens).",
        };
    }
    DynamicEffortBudget {
        effort: "medium",
        mode: EffortMode::Standard,
        max_tool_steps: 12,
        rationale: "Tarea estándar de código/inspección: esfuerzo medio equilibrado.",
    }
}

/// Estima si conviene compactar/rebasar el contexto según tokens frescos vs. caché caliente.
pub fn break_even(
    samples: [(u64, u64); 2],
    cache_weight: f64,
    handoff_input: u64,
) -> Option<HandoffEstimate> {
    let avg = |a: u64, b: u64| (a as f64 + b as f64) / 2.;
    let fresh = avg(samples[0].0, samples[1].0);
    let cached = avg(samples[0].1, samples[1].1);
    let context_tokens = (fresh + cached) as u64;
    if context_tokens < 35_000 {
        return None;
    }
    let cost_to_move = handoff_input as f64 + 1_200. * 4. + 3_500.;
    let gain = fresh + cached * cache_weight.clamp(0., 1.) - 1_500.;
    (gain * 2. > cost_to_move * 1.5).then(|| HandoffEstimate {
        context_tokens,
        net_two_turns: (gain * 2. - cost_to_move).round() as u64,
        turns_to_recover: (cost_to_move / gain).ceil() as u64,
    })
}
