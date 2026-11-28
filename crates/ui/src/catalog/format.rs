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

/// Color de acento del proveedor adaptado a modo oscuro o claro.
pub fn kind_accent(kind: AgentKind, is_dark: bool) -> Rgba {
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

/// Formatea un conteo de tokens con precisión legible (`1.25M`, `14.2k`, `950`).
pub fn fmt_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Insignia ultra-compacta de tokens para cabeceras minimalistas (`213M`, `2.4M`, `24k`, `320`).
pub fn fmt_tokens_short(n: u64) -> String {
    if n >= 10_000_000 {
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
