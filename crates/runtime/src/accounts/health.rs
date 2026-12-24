//! Verificación de salud previa al envío (`preflight`) y depuración de estadísticas acumuladas.

use orchestrator_core::AgentKind;

use super::pricing::{load_usage_events, load_usage_stats, save_usage_stats};
use super::types::{AccountTelemetry, AuthState, EnginePreflight, PersistedModelUsage};

/// Verificación local rápida de la salud de un motor usando su última `AccountTelemetry`.
/// Detecta sesión faltante, OAuth expirado, OpenCode inaccesible o ventanas agotadas (>=98%)
/// para que el Modo Automático y el failover omitan motores rotos antes de gastar turnos.
pub fn preflight_engine_health(
    kind: AgentKind,
    telemetry: Option<&AccountTelemetry>,
) -> EnginePreflight {
    let kind_label = match kind {
        AgentKind::ClaudeCode => "Claude",
        AgentKind::CodexCli => "Codex",
        AgentKind::Antigravity => "AGY",
        AgentKind::OpenCode => "OpenCode",
    };
    let Some(t) = telemetry else {
        return EnginePreflight {
            kind_label,
            healthy: true,
            reason: None,
        };
    };

    let transient_auth = matches!(
        t.auth_state,
        Some(AuthState::TokenNeedsRefresh { .. } | AuthState::ProbeError { transient: true, .. })
    );

    if let Some(state) = &t.auth_state {
        match state {
            AuthState::Connected | AuthState::TokenNeedsRefresh { .. } => {}
            AuthState::ProbeError { transient: true, .. } => {}
            AuthState::ProbeError {
                transient: false,
                proxy_error,
            } => {
                if !t.logged_in && kind != AgentKind::OpenCode {
                    return EnginePreflight {
                        kind_label,
                        healthy: false,
                        reason: t.note.clone().or_else(|| {
                            Some(if *proxy_error {
                                "Error de proxy VPN al comprobar sesión".into()
                            } else {
                                "Error al comprobar sesión del CLI".into()
                            })
                        }),
                    };
                }
            }
            AuthState::SessionExpired => {
                return EnginePreflight {
                    kind_label,
                    healthy: false,
                    reason: t
                        .note
                        .clone()
                        .or_else(|| Some("Sesión OAuth expirada (reconecta en Cuentas)".into())),
                };
            }
            AuthState::SignedOut => {
                if kind != AgentKind::OpenCode {
                    return EnginePreflight {
                        kind_label,
                        healthy: false,
                        reason: Some("Sin sesión activa (conecta en Cuentas)".into()),
                    };
                }
            }
            AuthState::CliUnavailable => {
                return EnginePreflight {
                    kind_label,
                    healthy: false,
                    reason: t
                        .note
                        .clone()
                        .or_else(|| Some(format!("CLI de {kind_label} no encontrado"))),
                };
            }
        }
    }

    if !transient_auth {
        let note_low = t.note.as_deref().unwrap_or("").to_ascii_lowercase();
        if note_low.contains("expirad")
            || note_low.contains("expired")
            || note_low.contains("unauthenticated")
            || note_low.contains("failed to authenticate")
            || note_low.contains("econnrefused")
            || note_low.contains("no encontrado")
        {
            return EnginePreflight {
                kind_label,
                healthy: false,
                reason: t.note.clone().or_else(|| Some("Auth o servicio caído".into())),
            };
        }
        if !t.logged_in && kind != AgentKind::OpenCode {
            return EnginePreflight {
                kind_label,
                healthy: false,
                reason: Some("Sin sesión activa (conecta en Cuentas)".into()),
            };
        }
    }
    let quota_exhausted = match kind {
        AgentKind::CodexCli => {
            !t.windows.is_empty() && t.windows.iter().any(|w| w.used_percent >= 98.0)
        }
        AgentKind::ClaudeCode => {
            let general_exhausted = t.windows.iter().any(|w| {
                let low = w.label.to_ascii_lowercase();
                let model_specific =
                    low.contains("sonnet") || low.contains("opus") || low.contains("haiku");
                !model_specific && w.used_percent >= 98.0
            });
            general_exhausted
                || (!t.windows.is_empty() && t.windows.iter().all(|w| w.used_percent >= 98.0))
        }
        AgentKind::Antigravity => {
            !t.windows.is_empty() && t.windows.iter().all(|w| w.used_percent >= 98.0)
        }
        AgentKind::OpenCode => false,
    };
    if quota_exhausted {
        return EnginePreflight {
            kind_label,
            healthy: false,
            reason: Some("Cuota agotada (100%)".into()),
        };
    }
    EnginePreflight {
        kind_label,
        healthy: true,
        reason: None,
    }
}

/// Reconstruye `usage_stats.json` desacumulando eventos de `usage_events.jsonl`,
/// conservando los totales históricos previos no acumulativos.
/// Devuelve `(modelos_actualizados, total_anterior, total_nuevo)`.
pub fn sanitize_legacy_usage_stats_from_events() -> Result<(usize, u64, u64), String> {
    let events = load_usage_events();
    if events.is_empty() {
        return Err("No hay eventos en usage_events.jsonl para depurar.".into());
    }
    let mut stats = load_usage_stats();
    let old_total: u64 = stats.values().map(|u| u.input + u.output + u.cache).sum();

    let mut sorted = events;
    sorted.sort_by_key(|e| e.ts_utc);

    let mut sessions: std::collections::HashMap<(String, String), Vec<(u64, u64, u64, i64)>> =
        std::collections::HashMap::new();
    let mut rebuilt: std::collections::HashMap<String, PersistedModelUsage> =
        std::collections::HashMap::new();

    for ev in &sorted {
        let proj = ev.project.clone().unwrap_or_default();
        let is_cum = ev.model_key.starts_with("AGY") || ev.model_key.starts_with("Codex");
        let (mut di, mut do_, mut dc) = (ev.input, ev.output, ev.cache);
        if is_cum && (ev.input > 0 || ev.output > 0 || ev.cache > 0) {
            let cands = sessions.entry((ev.model_key.clone(), proj)).or_default();
            let best = cands
                .iter()
                .enumerate()
                .filter(|&(_, &(pi, po, pc, pts))| {
                    ev.input >= pi
                        && ev.output >= po
                        && ev.cache >= pc
                        && (ev.ts_utc - pts).abs() < 86_400 * 2
                })
                .max_by_key(|&(_, &(pi, _, pc, _))| pi.saturating_add(pc))
                .map(|(idx, _)| idx);
            if let Some(idx) = best {
                let (pi, po, pc, _) = cands[idx];
                di = ev.input.saturating_sub(pi);
                do_ = ev.output.saturating_sub(po);
                dc = ev.cache.saturating_sub(pc);
                cands[idx] = (ev.input, ev.output, ev.cache, ev.ts_utc);
            } else {
                cands.push((ev.input, ev.output, ev.cache, ev.ts_utc));
            }
        }
        let entry = rebuilt.entry(ev.model_key.clone()).or_default();
        entry.input += di;
        entry.output += do_;
        entry.cache += dc;
        entry.thinking += ev.thinking.min(di.saturating_add(do_).max(ev.thinking));
        entry.turns += 1;
        if ev.api_cost_usd > 0.0 && ev.model_key.starts_with("Claude") {
            entry.cost += ev.api_cost_usd;
            entry.has_cost = true;
        }
    }

    let mut updated = 0usize;
    for (k, v) in rebuilt {
        if k.starts_with("Claude")
            && let Some(prev) = stats.get(&k)
            && prev.turns > v.turns
        {
            continue;
        }
        stats.insert(k, v);
        updated += 1;
    }
    save_usage_stats(&stats);
    let new_total: u64 = stats.values().map(|u| u.input + u.output + u.cache).sum();
    Ok((updated, old_total, new_total))
}
