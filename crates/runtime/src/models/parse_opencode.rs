//! Clasificación de tiers gratuitos y parser de la salida de `opencode models`.

use std::collections::BTreeSet;

use orchestrator_core::AgentKind;

use super::store::{DiscoveredModel, prettify_model_slug, retired_opencode_route};

fn provider_free_hint(prov: &str) -> Option<&'static str> {
    match prov {
        "cloudflare" => Some("Cloudflare Workers AI · 10k neurons/día"),
        "nvidia" => Some("NVIDIA NIM · free trial, sin tarjeta"),
        "vercel" => Some("Vercel AI Gateway · $5/mes de crédito"),
        "pollinations" => Some("Pollinations · gratis sin key"),
        "together" => Some("Together · 1 modelo a $0"),
        "zai" | "z-ai" => Some("Z.ai · GLM Flash a $0"),
        "cohere" => Some("Cohere trial · 1000 llamadas/mes"),
        _ => None,
    }
}

/// Indica si un modelo de Google Gemini pertenece al free tier oficial.
pub(crate) fn google_free_model(id: &str) -> bool {
    matches!(
        id.strip_prefix("google/").unwrap_or(id),
        "gemini-4-hydrogen"
            | "gemini-3.8-flash"
            | "gemini-3.6-flash"
            | "gemini-3.5-flash-lite"
            | "gemini-3.1-flash-lite"
            | "gemini-3-flash-preview"
            | "gemini-2.5-pro"
            | "gemini-2.5-flash"
            | "gemini-2.5-flash-lite"
    )
}

pub(super) fn model_is_free(prov: &str, id: &str) -> bool {
    match prov {
        "google" => google_free_model(id),
        "nvidia" | "pollinations" | "cohere" => true,
        "together" => id.to_ascii_lowercase().contains("ternary-bonsai-27b"),
        "zai" | "z-ai" => id.to_ascii_lowercase().contains("flash"),
        "cloudflare" | "vercel" | "mistral" | "cerebras" | "sambanova" => false,
        _ => is_opencode_free_id(id),
    }
}

pub(super) fn is_opencode_free_id(id: &str) -> bool {
    if id.starts_with("opencode-go/") {
        return false;
    }
    if id.starts_with("opencode/") && (id.ends_with("-free") || id.ends_with("big-pickle")) {
        return true;
    }
    if id.starts_with("openrouter/") && (id.ends_with(":free") || id.ends_with("/free")) {
        return true;
    }
    if let Some(model) = id.strip_prefix("github-copilot/") {
        return matches!(model, "gpt-5-mini" | "gpt-4.1" | "gpt-5.4-nano" | "gpt-4o");
    }
    id.starts_with("groq/") || id.ends_with(":free") || id.ends_with("-free")
}

pub(super) fn opencode_model_hint(provider: &str, id: &str, free: bool) -> String {
    if let Some(hint) = provider_free_hint(provider) {
        return hint.to_owned();
    }
    match provider {
        "opencode" => "Gratis OpenCode (Live)",
        "openrouter" => "Gratis OpenRouter",
        "github-copilot" if free => "Copilot Free (0x)",
        "github-copilot" => "GitHub Copilot",
        "mistral" => "Mistral API · sin free tier",
        "cerebras" => "Cerebras · trial $5 (requiere tarjeta)",
        "sambanova" => "SambaNova Cloud · free tier (verificar)",
        "google" if id.contains("carbon") => "Google Gemini 4 Carbon API (Live)",
        "google" if free => "Google Gemini · free tier",
        "google" => "Google Gemini API · de pago",
        "groq" => "Gratis Groq",
        "opencode-go" => "OpenCode Go (Inactivo si no pagas Go)",
        other => return format!("Proveedor {other}"),
    }
    .to_owned()
}

/// Parsea la salida de `opencode models` conservando rutas gratuitas y proveedores conectados.
pub fn parse_opencode_models_output(
    raw: &str,
    connected_providers: &[String],
) -> Vec<DiscoveredModel> {
    const DOTS_FREE: &str = "openrouter/dots-studio/dots-3-note-preview:free";
    let has_prov = |p: &str| connected_providers.iter().any(|c| c.eq_ignore_ascii_case(p));
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();

    // Bare route names are not evidence of configurable reasoning variants.
    let mut variants: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
    for line in raw.lines() {
        if let Some((route, level)) = line.trim().rsplit_once('#')
            && matches!(level, "low" | "medium" | "high" | "xhigh" | "max")
        {
            let levels = variants.entry(route).or_default();
            if !levels.iter().any(|s| s == level) { levels.push(level.into()); }
        }
    }
    let candidates = raw.lines().map(|line| (line, "opencode-cli")).chain(
        has_prov("openrouter").then_some((DOTS_FREE, "opencode-config-catalog")),
    );
    for (line, source) in candidates {
        let raw_id = line.trim();
        let id = raw_id.rsplit_once('#').filter(|(base,_)| variants.contains_key(base))
            .map_or(raw_id, |(base,_)| base);
        if id.is_empty() || !id.contains('/') || id.contains(' ') {
            continue;
        }
        if !seen.insert(id.to_ascii_lowercase()) {
            continue;
        }
        let lower = id.to_ascii_lowercase();
        if lower.contains("prompt-guard")
            || lower.contains("safeguard")
            || lower.contains("embedding")
        {
            continue;
        }

        let prov = id.split('/').next().unwrap_or("");
        if retired_opencode_route(AgentKind::OpenCode, id) {
            continue;
        }
        let free = model_is_free(prov, id);

        let keep = match prov {
            "opencode" => free,
            "openrouter" => free && (has_prov("openrouter") || id == "openrouter/openrouter/free"),
            "github-copilot" => has_prov("github-copilot"),
            "google" => {
                has_prov("google")
                    && (free
                        || id.contains("gemini-4-")
                        || id.contains("gemini-3")
                        || id.contains("gemini-2.5-pro")
                        || id.contains("gemini-pro-latest")
                        || id.contains("gemini-flash-latest"))
                    && !id.contains("robotics")
                    && !id.contains("computer-use")
            }
            "groq" => {
                has_prov("groq")
                    && (id.contains("gpt-oss-120b") || id.contains("qwen") || id.contains("llama-4"))
            }
            "opencode-go" => has_prov("opencode-go"),
            _ => has_prov(prov),
        };

        if !keep {
            continue;
        }

        let hint = opencode_model_hint(prov, id, free);

        let mut label = prettify_model_slug(id);
        match prov {
            "github-copilot" => label.push_str(" (Copilot)"),
            "google" => label.push_str(" (Google API)"),
            "groq" => label.push_str(" (Groq)"),
            "opencode-go" => label.push_str(" (Go)"),
            "nvidia" => label.push_str(" (NVIDIA)"),
            "cloudflare" => label.push_str(" (Cloudflare)"),
            "vercel" => label.push_str(" (Vercel)"),
            "together" => label.push_str(" (Together)"),
            "zai" | "z-ai" => label.push_str(" (Z.ai)"),
            "cohere" => label.push_str(" (Cohere)"),
            "pollinations" => label.push_str(" (Pollinations)"),
            _ => {}
        }

        out.push(DiscoveredModel {
            id: id.to_string(),
            label,
            kind: AgentKind::OpenCode,
            hint,
            efforts: variants.get(id).cloned().unwrap_or_default(),
            context_window: (id == DOTS_FREE).then_some(512 * 1024),
            is_free: free,
            source: if variants.contains_key(id) { "opencode-variants" } else { source }.into(),
        });
    }
    out
}
