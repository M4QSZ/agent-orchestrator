//! Inspección unificada de sesión, plan y cuotas en vivo para los 4 motores de Cockpit.

use orchestrator_core::AgentKind;

use super::agy::{read_agy_available_models, read_agy_quota};
use super::claude::{
    claude_home_dir, read_claude_local_meta, read_claude_oauth_quota,
    read_claude_recent_model_usage,
};
use super::codex::{codex_home_dir, read_codex_auth_meta, read_codex_quota_and_models_from_dir};
use super::opencode::{read_github_copilot_quota, read_opencode_stats_7d};
use super::profiles::run_hidden_status;
use super::types::AccountTelemetry;

/// Inspecciona detalles activos de inicio de sesión, plan y cuotas reales (ejecutar fuera del hilo UI).
pub fn inspect_account_and_plan(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> AccountTelemetry {
    match kind {
        AgentKind::ClaudeCode => inspect_claude(kind, profile, proxy),
        AgentKind::CodexCli => inspect_codex(kind, profile, proxy),
        AgentKind::Antigravity => inspect_antigravity(profile, proxy),
        AgentKind::OpenCode => inspect_opencode(profile, proxy),
    }
}

fn inspect_claude(kind: AgentKind, profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    let home = claude_home_dir(profile);
    let (meta_email, meta_plan, billing) = home
        .as_deref()
        .map(read_claude_local_meta)
        .unwrap_or((None, None, None));
    let models_usage = home
        .as_deref()
        .map(read_claude_recent_model_usage)
        .unwrap_or_default();
    let claude_windows = home
        .as_deref()
        .map(|h| read_claude_oauth_quota(h, proxy))
        .unwrap_or_default();
    let Ok(raw) = run_hidden_status(kind, profile, proxy) else {
        return AccountTelemetry {
            account_label: "Claude CLI no responde".into(),
            email: meta_email,
            plan_label: meta_plan,
            windows: claude_windows,
            models_usage,
            ..Default::default()
        };
    };
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw.trim()) {
        let logged_in = v.get("loggedIn").and_then(|b| b.as_bool()).unwrap_or(false);
        let email = v
            .get("email")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or(meta_email);
        let sub = v
            .get("subscriptionType")
            .or_else(|| v.get("planTier"))
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| match s.to_ascii_lowercase().as_str() {
                "pro" | "claude_pro" => "Claude Pro".to_string(),
                "max" | "claude_max" => "Claude Max".to_string(),
                "team" | "claude_team" => "Claude Team".to_string(),
                "enterprise" | "claude_enterprise" => "Claude Enterprise".to_string(),
                other => other.replace('_', " "),
            });
        let api_source = v.get("apiKeySource").and_then(|s| s.as_str()).unwrap_or("");
        let method = v
            .get("authMethod")
            .and_then(|s| s.as_str())
            .unwrap_or("claude.ai");
        let expires_short = v
            .get("loginExpiresAt")
            .and_then(|s| s.as_str())
            .and_then(|s| s.split('T').next())
            .map(str::to_string);
        let resolved_plan = sub
            .clone()
            .or(meta_plan.clone())
            .or_else(|| logged_in.then(|| "Claude Cuenta / API".to_string()));
        let note = if api_source.contains("managed key") && sub.is_none() {
            Some(match resolved_plan.as_deref() {
                Some(p) => format!(
                    "{p} en web, pero este CLI usa Console Managed Key ({}). Si ves 'Credit balance is too low', entra con suscripción Pro en `claude auth login`.",
                    billing.as_deref().unwrap_or("API wallet")
                ),
                None => "CLI conectado con Console Managed Key (usa saldo API).".into(),
            })
        } else {
            Some(match expires_short {
                Some(exp) => format!(
                    "Sesión Claude válida hasta {exp}. Desglose real de tokens por modelo abajo."
                ),
                None => "Desglose de uso por modelo (Opus / Fable / Sonnet / Haiku) y estado de suscripción."
                    .into(),
            })
        };
        return AccountTelemetry {
            logged_in,
            account_label: if logged_in {
                format!("Claude ({method})")
            } else {
                "Sin sesión iniciada".into()
            },
            email,
            plan_label: resolved_plan,
            providers: Vec::new(),
            windows: claude_windows,
            models_usage,
            note,
        };
    }
    let first = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Sin datos");
    AccountTelemetry {
        account_label: first.to_string(),
        email: meta_email,
        plan_label: meta_plan,
        models_usage,
        ..Default::default()
    }
}

fn inspect_codex(kind: AgentKind, profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    let status_txt = run_hidden_status(kind, profile, proxy).unwrap_or_default();
    let first = status_txt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Sesión sin comprobar")
        .to_string();
    let logged_in = first.to_ascii_lowercase().contains("logged in");
    let home_opt = codex_home_dir(profile);
    let (jwt_email, jwt_plan) = home_opt
        .as_deref()
        .map(read_codex_auth_meta)
        .unwrap_or((None, None));
    let (plan_label, windows, note, models_usage) = home_opt
        .as_deref()
        .map(read_codex_quota_and_models_from_dir)
        .unwrap_or((None, Vec::new(), None, Vec::new()));
    let resolved_plan = plan_label.or(jwt_plan);
    let resolved_note = note.or_else(|| {
        if windows.is_empty() {
            Some("Usa Codex al menos una vez para ver sus barras de cuota 5h/7d.".into())
        } else {
            None
        }
    });
    AccountTelemetry {
        logged_in,
        account_label: if logged_in {
            "ChatGPT / Codex".into()
        } else {
            first
        },
        email: jwt_email,
        plan_label: resolved_plan,
        providers: Vec::new(),
        windows,
        models_usage,
        note: resolved_note,
    }
}

fn inspect_antigravity(profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    crate::bridges::sanitize_antigravity_mcp_config();
    let (agy_models, windows) = std::thread::scope(|s| {
        let m_handle = s.spawn(|| read_agy_available_models(profile, proxy));
        let w_handle = s.spawn(|| read_agy_quota(profile, proxy));
        (
            m_handle.join().unwrap_or_default(),
            w_handle.join().unwrap_or_default(),
        )
    });
    if agy_models.is_empty() && windows.is_empty() {
        return AccountTelemetry {
            account_label: "Sin sesión".into(),
            note: Some("Pulsa Entrar para conectar tu cuenta de Google.".into()),
            ..Default::default()
        };
    }
    AccountTelemetry {
        logged_in: true,
        account_label: "Antigravity".into(),
        email: None,
        plan_label: Some("Antigravity".into()),
        providers: Vec::new(),
        note: windows
            .is_empty()
            .then(|| "Antigravity no devolvió cuotas en agy -p /usage.".into()),
        windows,
        models_usage: agy_models,
    }
}

fn inspect_opencode(profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    let providers = crate::models::read_opencode_connected_providers();
    let (models_usage, copilot) = std::thread::scope(|s| {
        let u_handle = s.spawn(|| read_opencode_stats_7d(profile, proxy));
        let c_handle = s.spawn(|| read_github_copilot_quota(proxy));
        (
            u_handle.join().unwrap_or_default(),
            c_handle.join().unwrap_or(None),
        )
    });
    let has_copilot_auth = providers.iter().any(|p| p == "github-copilot");
    let n = providers.len();
    let (plan_label, windows, extra_note) = match copilot {
        Some((cp_plan, cp_wins)) => {
            let status_note = if has_copilot_auth {
                format!(
                    "{cp_plan} conectado en OpenCode + OpenRouter :free. xAI Grok no tiene API directa gratis."
                )
            } else {
                format!(
                    "{cp_plan} disponible en tu GitHub (pulsa «Conectar Copilot Free» arriba). xAI Grok no tiene API directa gratis."
                )
            };
            (
                Some(if n > 0 {
                    format!("{cp_plan} · {n} APIs")
                } else {
                    cp_plan
                }),
                cp_wins,
                status_note,
            )
        }
        None => (
            Some(if n > 0 {
                format!("OpenCode + {n} APIs")
            } else {
                "OpenCode Free".into()
            }),
            Vec::new(),
            "Estadísticas reales de 7 días (`opencode stats`) + OpenRouter :free. xAI Grok no tiene API directa gratis."
                .into(),
        ),
    };
    let cli_ready = crate::updater::is_engine_cli_installed(AgentKind::OpenCode);
    AccountTelemetry {
        logged_in: !providers.is_empty() || cli_ready,
        account_label: if n > 0 {
            format!("OpenCode · {n} APIs")
        } else if cli_ready {
            "IA Gratis (lista $0)".into()
        } else {
            "OpenCode Free".into()
        },
        email: None,
        plan_label,
        providers,
        windows,
        models_usage,
        note: Some(extra_note),
    }
}
