//! Tarjetas de referencia (hover specs) para modelos principales de Claude, Codex y Antigravity.

use orchestrator_core::AgentKind;

use super::hover_spec_opencode::opencode_hover_tuple;

/// Metadatos estructurados mostrados al pasar el cursor por el selector de modelos.
pub struct ModelHoverSpec {
    pub tier: &'static str,
    pub tokens: &'static str,
    pub img_in: &'static str,
    pub img_out: &'static str,
    pub specialty: &'static str,
}

/// Devuelve perfil de referencia, ventana de contexto, soporte visual y especialidad de un modelo.
pub fn model_hover_spec(kind: AgentKind, id: &str) -> ModelHoverSpec {
    let lower = id.to_ascii_lowercase();
    let (tier, tokens, img_in, img_out, specialty) = match lower.as_str() {
        "claude-fable-5-2" | "claude-fable-5-2[1m]" => (
            "Tier S · Razonamiento largo",
            "1M ctx · 128K out",
            "Sí",
            "No",
            "Arquitectura profunda, matemáticas y repos multi-archivo (lento).",
        ),
        "claude-opus-5-5" | "opus" => (
            "Tier S+ · Código / 3D / Texto ($4/$20)",
            "1M ctx · 128K out",
            "Sí",
            "No",
            "Top SWE-bench & LMArena: bugs imposibles, refactors multi-archivo y Blender/Roblox 3D. Cuota 7d ajustada.",
        ),
        "claude-sonnet-5-5" | "sonnet" => (
            "Tier A+ · Código diario / UI / Texto S ($2/$10)",
            "1M ctx · 128K out",
            "Sí",
            "No",
            "Gran equilibrio diario código + UI + redacción natural sin quemar la cuota semanal.",
        ),
        "claude-haiku-5-5" | "haiku" => (
            "Tier B- · Micro-edits y resúmenes rápidos",
            "1M ctx · 128K out",
            "Sí",
            "No",
            "Ultra rápido (~24s) para ediciones triviales y lectura; flojo en arquitectura o 3D.",
        ),
        "claude-opus-4-8" => (
            "Tier A · Clásico Anthropic",
            "200K ctx",
            "Sí",
            "No",
            "Compatibilidad con flujos anteriores de Claude.",
        ),
        "gpt-6.2-astra" | "gpt-6-astra" => (
            "Tier S+ · 3D / Math / Ingeniería extrema ($8-10/$40-50)",
            "272K ctx",
            "Sí",
            "No",
            "Flagship OpenAI para 3D/geometría y problemas extremos. Lento y devora cuota Plus: usar solo como último recurso.",
        ),
        "gpt-6.2-sol" | "gpt-6.1-sol" => (
            "Tier S- · Código diario · Valor S+ ($2/$10)",
            "500K ctx",
            "Sí",
            "No",
            "Caballo de batalla diario en Codex Plus para Rust/código multi-archivo con excelente duración de cuota.",
        ),
        "gpt-6.1-terra" => (
            "Tier S+ Visión/UI · Código B+",
            "500K ctx",
            "Sí",
            "No",
            "Especialista en capturas, inspección visual y diseño UI. Para código puro mejor GPT-6.2 Sol o Neon.",
        ),
        "codex-auto-review" => (
            "Tier A+ · Auditoría y revisión de código (Codex)",
            "500K ctx",
            "Sí",
            "No",
            "Especializado en revisar diffs, bugs sutiles y PRs dentro de Codex Plus.",
        ),
        "gpt-reserve" => (
            "Tier A · Modelo reserva Codex",
            "500K ctx",
            "Sí",
            "No",
            "Ruta de respaldo dentro de tu plan Codex Plus.",
        ),
        "gpt-6-luna" => (
            "Tier B · Helper rápido en Codex Plus",
            "1M ctx · 128K out",
            "Sí",
            "No",
            "Tareas ligeras, tests rápidos y extracción de datos; corto para arquitectura o 3D complejo.",
        ),
        "gpt-5.6-sol" => (
            "Tier B · Ligero",
            "1M ctx · 128K out",
            "Sí",
            "No",
            "Consultas cortas y bajo consumo.",
        ),
        "gemini-4-carbon" | "google/gemini-4-carbon" => (
            "Tier S+ · Gemini 4 Carbon (Live)",
            "1M ctx · 65K out",
            "Sí",
            "No",
            "Nueva familia Gemini 4 Carbon detectada automáticamente al habilitarse en Antigravity/Google.",
        ),
        s if s.contains("orchestrator-neon") => (
            "Tier S · Orquestador AGY (Neon)",
            "1M ctx · Subagentes nativos",
            "Sí",
            "No",
            "Orquestador interno de Google basado en Neon. Rápido dentro de AGY; dependiente de créditos Google.",
        ),
        s if s == "gemini-pro-orchestrator" => (
            "Tier S+ · Orquestador AGY (Carbon)",
            "1M ctx · Subagentes nativos",
            "Sí",
            "No",
            "Orquestador interno de Google basado en Carbon para planificación y ejecución compleja.",
        ),
        s if s.contains("orchestrator-argon") || s.contains("orchestrator-g1-pro") => (
            "Tier S · Orquestador AGY (Argon)",
            "1M ctx · Subagentes nativos",
            "Sí",
            "No",
            "Orquestador interno de Google para planificación larga. Más lento que Neon; dependiente de créditos Google.",
        ),
        s if s.contains("gemini-4-neon") => (
            "Tier S · Código / Visión · Valor S+ ($3/$15 · 95% caché)",
            "1M ctx · 65K out",
            "Sí",
            "No",
            ">91% LiveCodeBench/DeepSWE: mejor relación calidad/velocidad en AGY, muy por encima de Hydrogen.",
        ),
        s if s.contains("gemini-4-argon") => (
            "Tier S · Razonamiento pesado 1M ($2-4/$10-20)",
            "1M ctx · 32K out",
            "Sí",
            "No",
            "Razonamiento profundo y refactors largos de 1M ctx. Más lento que Neon (~99s).",
        ),
        s if s.contains("gemini-4-hydrogen") => (
            "Tier B+ · Gemini 4 rápido diario (A en UI)",
            "1M ctx · 65K out",
            "Sí",
            "No",
            "Tier rápido/diario para UI y tareas medianas estirando créditos AGY. Debajo de Neon y Argon en código duro.",
        ),
        s if s.contains("gemini-3.8-flash") => (
            "Tier C Código · D 3D · Ingesta 1M rápida",
            "1M ctx · 65K out",
            "Sí",
            "No",
            "Solo para tragar logs, PDFs o videos largos (~12s). NO usar para programar serio ni 3D.",
        ),
        "gpt-oss-120b" => (
            "Tier B · Open-weight 120B",
            "131K ctx",
            "No",
            "No",
            "Modelo abierto generalista vía Antigravity.",
        ),
        other => opencode_hover_tuple(kind, other),
    };
    ModelHoverSpec {
        tier,
        tokens,
        img_in,
        img_out,
        specialty,
    }
}

/// Formatea un tooltip legible para la tarjeta flotante del selector de modelos.
pub fn model_hover_tooltip(kind: AgentKind, id: &str, label: &str) -> String {
    let spec = model_hover_spec(kind, id);
    format!(
        "{label}\n• Perfil: {}\n• Límite: {}\n• Imágenes: Acepta {} | Genera {}\n• Uso ideal: {}",
        spec.tier, spec.tokens, spec.img_in, spec.img_out, spec.specialty
    )
}
