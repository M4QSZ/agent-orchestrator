//! Helpers visuales de formato para esfuerzos, nombres cortos de motor, acentos y conteo de tokens.

use gpui::{Rgba, rgb};
use orchestrator_core::AgentKind;

/// Etiqueta corta de nivel de razonamiento para botones del composer.
pub fn effort_label(effort: Option<&str>) -> &'static str {
    match effort {
        None => "Auto",
        Some("low") => "Bajo",
        Some("medium") => "Med",
        Some("high") => "Alto",
        Some("xhigh") => "XHigh",
        Some("max") => "Máx",
        Some("ultra") => "Ultra",
        _ => "Auto",
    }
}

/// Nombre corto de cada motor de agente.
pub fn kind_short(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::ClaudeCode => "Claude",
        AgentKind::CodexCli => "Codex",
        AgentKind::Antigravity => "AGY",
        AgentKind::OpenCode => "OpenCode",
    }
}

/// Etiqueta compacta para la pill y cabecera Stage 1 cuando el logo de marca ya está visible.
/// Omite prefijos redundantes (`Gemini`, `Claude`, `GPT-` en Codex) y el número de generación
/// solo en nombres únicos (`Gemini 4 Neon` -> `Neon`), conservándolo si habría choque (`3.8 Flash`, `6.2 Sol`).
pub fn compact_model_label(kind: AgentKind, label: &str) -> String {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "claude auto" | "codex auto" | "antigravity auto" | "opencode auto"
    ) {
        return "Auto".into();
    }
    if lower.starts_with("gemini ") && trimmed.len() > 7 {
        let rest = trimmed[7..].trim();
        if let Some(after_gen) = rest.strip_prefix("4 ").map(str::trim).filter(|s| !s.is_empty()) {
            let first_word = after_gen
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_generic_tier = matches!(
                first_word.as_str(),
                "flash" | "pro" | "ultra" | "mini" | "nano" | "lite" | "image" | "preview"
            ) || first_word.chars().next().is_some_and(|c| c.is_ascii_digit());
            if !is_generic_tier {
                return after_gen.to_string();
            }
        }
        return rest.to_string();
    }
    if lower.starts_with("claude ") && trimmed.len() > 7 {
        return trimmed[7..].trim().to_string();
    }
    if kind == AgentKind::CodexCli {
        if lower.starts_with("gpt-") && trimmed.len() > 4 {
            return trimmed[4..].trim().to_string();
        }
        if lower.starts_with("gpt ") && trimmed.len() > 4 {
            return trimmed[4..].trim().to_string();
        }
        if lower.starts_with("codex ") && trimmed.len() > 6 {
            return trimmed[6..].trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Color de acento del proveedor adaptado al tema activo, monocromático y alto contraste.
pub fn kind_accent(kind: AgentKind, is_dark: bool) -> Rgba {
    let pal = crate::theme::current_palette();
    if pal.monochrome {
        return match kind {
            AgentKind::ClaudeCode => pal.primary,
            AgentKind::CodexCli => pal.fg,
            AgentKind::Antigravity => pal.sel,
            AgentKind::OpenCode => pal.warn,
        };
    }
    if pal.high_contrast {
        return match kind {
            AgentKind::ClaudeCode => if is_dark { rgb(0xffa485) } else { rgb(0x8c2d0c) },
            AgentKind::CodexCli => pal.fg,
            AgentKind::Antigravity => if is_dark { rgb(0x8ec5ff) } else { rgb(0x0b4ec2) },
            AgentKind::OpenCode => pal.primary,
        };
    }
    match kind {
        AgentKind::ClaudeCode => {
            if is_dark {
                rgb(0xd97757)
            } else {
                rgb(0xc6613f)
            }
        }
        AgentKind::CodexCli => {
            if is_dark {
                rgb(0xf4f4f5)
            } else {
                rgb(0x18181b)
            }
        }
        AgentKind::Antigravity => {
            if is_dark {
                rgb(0x5b95ff)
            } else {
                rgb(0x1a73e8)
            }
        }
        AgentKind::OpenCode => {
            if is_dark {
                rgb(0xe4e4e7)
            } else {
                rgb(0x27272a)
            }
        }
    }
}

/// Formatea un conteo de tokens con precisión legible (`14.20B`, `1.25M`, `14.2k`, `950`).
pub fn fmt_tokens(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2}B", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Insignia ultra-compacta de tokens para cabeceras minimalistas (`1.2B`, `213M`, `2.4M`, `24k`, `320`).
pub fn fmt_tokens_short(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.1}B", n as f64 / 1_000_000_000.0)
    } else if n >= 10_000_000 {
        format!("{:.0}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.0}k", n as f64 / 1_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_model_label_removes_brand_and_safe_generation_prefixes() {
        assert_eq!(compact_model_label(AgentKind::Antigravity, "Gemini 4 Neon"), "Neon");
        assert_eq!(compact_model_label(AgentKind::Antigravity, "Gemini 4 Hydrogen"), "Hydrogen");
        assert_eq!(compact_model_label(AgentKind::Antigravity, "Gemini 4 Argon"), "Argon");
        assert_eq!(compact_model_label(AgentKind::Antigravity, "Gemini 4 Carbon"), "Carbon");
        assert_eq!(compact_model_label(AgentKind::Antigravity, "Gemini 3.8 Flash"), "3.8 Flash");
        assert_eq!(compact_model_label(AgentKind::Antigravity, "Antigravity Auto"), "Auto");
        assert_eq!(compact_model_label(AgentKind::ClaudeCode, "Opus 5.5"), "Opus 5.5");
        assert_eq!(compact_model_label(AgentKind::ClaudeCode, "Claude Opus 5.5"), "Opus 5.5");
        assert_eq!(compact_model_label(AgentKind::ClaudeCode, "Claude Auto"), "Auto");
        assert_eq!(compact_model_label(AgentKind::CodexCli, "GPT-6.2 Sol"), "6.2 Sol");
        assert_eq!(compact_model_label(AgentKind::CodexCli, "GPT-5.6 Sol"), "5.6 Sol");
        assert_eq!(compact_model_label(AgentKind::CodexCli, "Codex Auto Review"), "Auto Review");
        assert_eq!(compact_model_label(AgentKind::CodexCli, "Codex Auto"), "Auto");
        assert_eq!(
            compact_model_label(AgentKind::OpenCode, "Gemini 3 Flash (Chat)"),
            "3 Flash (Chat)"
        );
        assert_eq!(
            compact_model_label(AgentKind::OpenCode, "DeepSeek V4.1 Flash Free"),
            "DeepSeek V4.1 Flash Free"
        );
    }
}
