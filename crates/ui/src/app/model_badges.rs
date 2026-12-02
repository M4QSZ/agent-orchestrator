//! Perfiles de especialidad de modelos, insignias de nivel y desglose de costos API.

use super::*;

pub(in crate::app) fn tier_badge_colors(tier: &str, is_dark: bool) -> (gpui::Rgba, gpui::Rgba) {
    let pal = crate::theme::current_palette();
    if pal.monochrome {
        return match tier {
            "S+" => (pal.primary_fg, pal.primary),
            "S" | "S-" => (pal.primary, pal.pill_active_bg),
            "A+" | "A" => (pal.fg, pal.pill_active_bg),
            "B+" | "B" | "B-" => (pal.warn, pal.pill_bg),
            "C" | "D" | "F" => (pal.err, pal.row_active),
            _ => (pal.warn, pal.pill_bg),
        };
    }
    if pal.high_contrast {
        return match tier {
            "S+" => (if is_dark { rgb(0xfff799) } else { rgb(0x5c3400) }, if is_dark { rgba(0xeab3084c) } else { rgba(0xeab30836) }),
            "S" | "S-" => (if is_dark { rgb(0xfde047) } else { rgb(0x6b3a00) }, if is_dark { rgba(0xf59e0b3c) } else { rgba(0xf59e0b2e) }),
            "A+" | "A" => (if is_dark { rgb(0x7dd3fc) } else { rgb(0x004a77) }, if is_dark { rgba(0x0ea5e93a) } else { rgba(0x0ea5e92a) }),
            "B+" | "B" | "B-" => (pal.fg, pal.pill_active_bg),
            "C" => (if is_dark { rgb(0xfdba74) } else { rgb(0x7c2d12) }, if is_dark { rgba(0xf973163c) } else { rgba(0xf973162a) }),
            "D" | "F" => (if is_dark { rgb(0xfca5a5) } else { rgb(0x7f1d1d) }, if is_dark { rgba(0xef444440) } else { rgba(0xef44442e) }),
            _ => (pal.fg, pal.pill_bg),
        };
    }
    match tier {
        "S+" => (if is_dark { rgb(0xfef08a) } else { rgb(0x854d0e) }, rgba(0xeab30838)),
        "S" | "S-" => (if is_dark { rgb(0xfbbf24) } else { rgb(0x92400e) }, rgba(0xf59e0b26)),
        "A+" | "A" => (if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) }, rgba(0x0ea5e924)),
        "B+" | "B" | "B-" => (if is_dark { rgb(0xa1a1aa) } else { rgb(0x52525b) }, rgba(0x71717a22)),
        "C" => (if is_dark { rgb(0xfb923c) } else { rgb(0x9a3412) }, rgba(0xf9731622)),
        "D" | "F" => (if is_dark { rgb(0xf87171) } else { rgb(0x991b1b) }, rgba(0xef444428)),
        _ => (if is_dark { rgb(0x71717a) } else { rgb(0x71717a) }, rgba(0x71717a18)),
    }
}

/// Returns `(tier, specialty_summary, searchable_keywords)` for the model selector so users can
/// see verified Nov-2026 tiers (`F -> S+`) and what each model is best at (Orquestar, Código, 3D/CAD, Visión/UI, Lectura $0, Evitar).
pub(in crate::app) fn model_specialty_profile(
    kind: AgentKind,
    model_id: &str,
    label: &str,
    is_free_hint: bool,
) -> (&'static str, &'static str, &'static str) {
    let lower = format!("{} {}", model_id, label).to_ascii_lowercase();
    let cost_tier = router::classify_cost_tier(kind, model_id, is_free_hint);
    if cost_tier == router::CostTier::GoInactive {
        return ("B", "Plan OpenCode Go (opcional · requiere suscripción)", "go opcional opencode");
    }
    if lower.starts_with("groq/") || lower.contains("qwen3.8-27b") {
        return ("F", "Evitar · Tope 7K ITPM rompe tools", "f evitar groq qwen");
    }
    if lower.contains("opus-5-5") || lower.contains("opus 5.5") || lower == "opus" {
        return (
            "S+",
            "Código · 3D/Blender · Texto · Cuota 7d corta",
            "s+ orquestar codigo refactor arquitectura 3d blender roblox texto claude anthropic",
        );
    }
    if lower.contains("gpt-6.2-astra") || lower.contains("astra") {
        return (
            "S+",
            "3D/CAD · Math · Código extremo (lento/caro)",
            "s+ 3d cad blender roblox geometria math codigo gpt codex openai",
        );
    }
    if lower.contains("carbon") {
        return (
            "S+",
            "Flagship Google · Código · 1M ctx",
            "s+ codigo orquestar vision 1m gemini carbon antigravity",
        );
    }
    if lower.contains("neon") {
        return (
            "S",
            "Código · Orquestar · Visión · Valor S+",
            "s orquestar codigo auditoria revision vision ui 1m valor gemini neon antigravity",
        );
    }
    if lower.contains("argon") || lower.contains("g1-pro") || lower.contains("fable") {
        return (
            "S",
            "Razonamiento pesado · Arquitectura 1M",
            "s orquestar arquitectura razonamiento contexto largo 1m codigo argon fable",
        );
    }
    if lower.contains("sol") && kind == AgentKind::CodexCli {
        return (
            "S-",
            "Código diario · Multi-archivo · Valor S+",
            "s- codigo diario edicion refactor rust valor cuota gpt sol codex openai",
        );
    }
    if lower.contains("sonnet-5-5") || lower.contains("sonnet 5.5") || lower == "sonnet" {
        return (
            "A+",
            "Código diario · UI · Texto S · Equilibrado",
            "a+ orquestar codigo ui frontend texto guiones claude sonnet anthropic",
        );
    }
    if lower.contains("terra") {
        return (
            "B+",
            "Visión/UI S+ · Capturas · Código B+",
            "b+ s+ vision ui capturas wireframe 3d gpt terra codex openai",
        );
    }
    if lower.contains("hydrogen") {
        return (
            "B+",
            "Rápido diario · UI A · Debajo de Neon",
            "b+ ui rapido diario 1m gemini hydrogen antigravity",
        );
    }
    if lower.contains("luna") {
        return (
            "B",
            "Helper rápido · Tests simples (no 3D)",
            "b codigo ligero tests rapido gpt luna codex openai",
        );
    }
    if lower.contains("haiku") {
        return (
            "B-",
            "Micro-edits · Resúmenes rápidos (no 3D)",
            "b- rapido resumen micro edits lectura haiku claude",
        );
    }
    if lower.contains("nemotron-3-ultra-550b") {
        return (
            "D",
            "Razonamiento B · Sin visión · 429 OpenRouter",
            "d b gratis razonamiento openrouter nemotron cola",
        );
    }
    if lower.contains("3.8-flash") || lower.contains("3.8 flash") {
        return (
            "C",
            "Ingesta 1M (PDF/logs) · NO código/3D",
            "c info lectura pdf logs video 1m rapido flash no codigo",
        );
    }
    if lower.contains("deepseek-v4.1-flash") || lower.contains("deepseek") {
        return (
            "C",
            "Lectura/Búsqueda $0 · NO es V4 Pro · NO 3D",
            "c deepseek gratis lectura busqueda resumen info no codigo",
        );
    }
    if lower.contains("codex-auto-review") {
        return (
            "A+",
            "Auditoría · Revisión de diffs y PRs",
            "a+ codex review auditoria revision bugs pr openai",
        );
    }
    if lower.contains("gpt-reserve") {
        return (
            "A",
            "Respaldo Codex · Código general",
            "a codex reserve respaldo codigo gpt openai",
        );
    }
    if lower.contains("tidepool") || lower.contains("longcat") || lower.contains("lightning-free") {
        return (
            "C",
            "Lectura/Búsqueda $0 · Zen Free (no 3D)",
            "c gratis zen lectura busqueda resumen rapido info",
        );
    }
    if lower.contains("copilot") {
        return (
            "B",
            "Gratis 0x (con login) · Tareas simples",
            "b copilot github gratis 0x lectura ligero",
        );
    }
    if lower.contains("vl") || lower.contains("vision") || lower.contains("image") {
        return (
            "C",
            "Visión/Lectura $0 · No código pesado",
            "c vision multimodal capturas gratis lectura",
        );
    }
    if cost_tier == router::CostTier::Free {
        return (
            "C",
            "Lectura/Resumen $0 · No código pesado",
            "c gratis info rapido lectura resumen",
        );
    }
    match kind {
        AgentKind::ClaudeCode => ("A", "Código · Arquitectura · Edición", "a codigo arquitectura claude"),
        AgentKind::CodexCli => ("A", "Código · Refactor · Terminal", "a codigo refactor gpt codex"),
        AgentKind::Antigravity => ("A", "Multimodal · Contexto largo", "a codigo vision gemini antigravity"),
        AgentKind::OpenCode => ("C", "API externa · Selección manual", "c api externa opencode"),
    }
}

pub(in crate::app) fn model_tier_badge(
    kind: AgentKind,
    model_id: &str,
    is_free_hint: bool,
    is_dark: bool,
) -> (&'static str, gpui::Rgba, gpui::Rgba) {
    let green = if is_dark { rgb(0x4ade80) } else { rgb(0x15803d) };
    let green_bg = rgba(0x22c55e24);
    let sky = if is_dark { rgb(0x38bdf8) } else { rgb(0x0369a1) };
    let sky_bg = rgba(0x0ea5e924);
    let amber = if is_dark { rgb(0xfbbf24) } else { rgb(0xb45309) };
    let amber_bg = rgba(0xf59e0b24);
    let indigo = if is_dark { rgb(0xa5b4fc) } else { rgb(0x4338ca) };
    let indigo_bg = rgba(0x6366f124);
    let coral = if is_dark { rgb(0xfb923c) } else { rgb(0xc2410c) };
    let coral_bg = rgba(0xf9731624);
    let emerald = if is_dark { rgb(0x34d399) } else { rgb(0x047857) };
    let emerald_bg = rgba(0x10b98124);
    let blue = if is_dark { rgb(0x60a5fa) } else { rgb(0x1d4ed8) };
    let blue_bg = rgba(0x3b82f624);
    let neutral = if is_dark { rgb(0xa1a1aa) } else { rgb(0x52525b) };
    let neutral_bg = rgba(0x71717a22);

    match kind {
        AgentKind::ClaudeCode => ("CLAUDE", coral, coral_bg),
        AgentKind::CodexCli => ("CODEX", emerald, emerald_bg),
        AgentKind::Antigravity => ("Antigravity", blue, blue_bg),
        AgentKind::OpenCode => {
            match router::classify_cost_tier(kind, model_id, is_free_hint) {
                router::CostTier::GoInactive => ("GO PLAN", amber, amber_bg),
                router::CostTier::Free if model_id.starts_with("github-copilot/") => {
                    ("FREE 0x", sky, sky_bg)
                }
                router::CostTier::Free => ("GRATIS", green, green_bg),
                router::CostTier::UnverifiedApi => ("API SIN TARIFA", indigo, indigo_bg),
                _ if model_id.is_empty() => ("AUTO", neutral, neutral_bg),
                _ => ("API", indigo, indigo_bg),
            }
        }
    }
}

pub(in crate::app) fn compact_model_row_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("openrouter/") {
        return rest
            .split('/')
            .next_back()
            .unwrap_or(rest)
            .replace("-a55b", "")
            .to_string();
    }
    trimmed.to_string()
}

pub(in crate::app) fn thread_api_cost_breakdown(thread: &ChatThread) -> (f64, Vec<(String, u64, f64, bool)>) {
    let mut by_model: HashMap<String, (u64, f64, bool)> = HashMap::new();
    let mut total_usd = 0.0f64;
    for turn in &thread.turns {
        if turn.is_user {
            continue;
        }
        let tok = turn.usage.total_for(turn.kind);
        if tok == 0 && !turn.usage.has_cost {
            continue;
        }
        let key = format!("{} · {}", kind_short(turn.kind), turn.model_label);
        let usd = if turn.usage.has_cost && turn.usage.cost > 0.0 {
            turn.usage.cost
        } else {
            accounts::estimate_api_cost_usd(&key, turn.usage.input, turn.usage.output, turn.usage.cache)
        };
        let is_free = accounts::is_free_model_label(&key);
        total_usd += usd;
        let entry = by_model.entry(key).or_insert((0, 0.0, is_free));
        entry.0 += tok;
        entry.1 += usd;
    }
    let mut rows: Vec<(String, u64, f64, bool)> = by_model
        .into_iter()
        .map(|(k, (tok, usd, is_free))| (k, tok, usd, is_free))
        .collect();
    rows.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
    (total_usd, rows)
}

