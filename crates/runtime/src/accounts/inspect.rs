//! Inspección unificada de sesión, plan y cuotas en vivo para los 4 motores de Cockpit.

use orchestrator_core::AgentKind;

use super::agy::{read_agy_available_models, read_agy_quota};
use super::claude::{
    ClaudeCredentialsState, ClaudeUsageFetchOutcome, acquire_claude_probe_lock, claude_home_dir,
    classify_probe_error, fetch_claude_usage_windows_locked, read_claude_credentials_state,
    read_claude_local_meta, read_claude_quota_windows, read_claude_recent_model_usage,
};
use super::codex::{
    codex_auth_has_tokens, codex_home_dir, parse_codex_login_status, read_codex_auth_meta,
    read_codex_quota_and_models_from_dir,
};
use super::opencode::read_opencode_stats_7d;
use super::profiles::run_hidden_status;
use super::types::{AccountTelemetry, AuthState, ModelTokenStat, PlanQuotaWindow};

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

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_claude_telemetry_from_probe(
    status_res: Result<&str, &str>,
    creds: &ClaudeCredentialsState,
    meta_email: Option<String>,
    meta_plan: Option<String>,
    billing: Option<String>,
    cached_windows: Vec<PlanQuotaWindow>,
    usage_out: ClaudeUsageFetchOutcome,
    models_usage: Vec<ModelTokenStat>,
    cli_installed: bool,
    now_utc: i64,
) -> AccountTelemetry {
    let local_plan = meta_plan.clone().or_else(|| creds.subscription_type.clone());
    let has_valid_refresh = creds.refresh_token_valid_at(now_utc);
    let has_valid_access = creds.access_token_valid_at(now_utc);
    let has_local_session = has_valid_access || has_valid_refresh;
    let windows = if !usage_out.windows.is_empty() {
        usage_out.windows
    } else {
        cached_windows
    };

    let raw = match status_res {
        Ok(raw) => raw,
        Err(err) => {
            let (transient, proxy_error, auth_error) = classify_probe_error(err);
            if has_local_session {
                let auth_state = if !has_valid_access && has_valid_refresh {
                    AuthState::TokenNeedsRefresh {
                        refresh_valid_until: creds.refresh_token_expires_at,
                    }
                } else {
                    AuthState::ProbeError {
                        transient: transient || !auth_error,
                        proxy_error,
                    }
                };
                let note = if proxy_error {
                    "Proxy VPN no disponible aún; sesión local de Claude vigente (se comprobará al reconectar)."
                        .to_string()
                } else if !has_valid_access && has_valid_refresh {
                    "Token de acceso pendiente de renovación automática; sesión de Claude vigente."
                        .to_string()
                } else {
                    "Claude CLI tardó en responder; manteniendo sesión local activa.".to_string()
                };
                return AccountTelemetry {
                    logged_in: true,
                    account_label: "Claude (claude.ai)".into(),
                    email: meta_email,
                    plan_label: local_plan,
                    providers: Vec::new(),
                    windows,
                    models_usage,
                    note: Some(note),
                    auth_state: Some(auth_state),
                };
            }
            let auth_state = if !cli_installed {
                AuthState::CliUnavailable
            } else if creds.exists && creds.has_refresh_token && !has_valid_refresh {
                AuthState::SessionExpired
            } else {
                AuthState::ProbeError {
                    transient,
                    proxy_error,
                }
            };
            return AccountTelemetry {
                logged_in: false,
                account_label: if !cli_installed {
                    "Claude CLI no encontrado".into()
                } else {
                    "Claude CLI no responde".into()
                },
                email: meta_email,
                plan_label: local_plan,
                windows,
                models_usage,
                note: Some(err.to_string()),
                auth_state: Some(auth_state),
                ..Default::default()
            };
        }
    };

    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw.trim()) {
        let cli_logged_in = v.get("loggedIn").and_then(|b| b.as_bool()).unwrap_or(false);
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

        // Si el CLI reporta loggedIn=false pero existe un refreshToken vigente en disco,
        // no degradar a "Sin sesión": marcar como TokenNeedsRefresh.
        let effective_logged_in = cli_logged_in || has_valid_refresh;
        let auth_state = if cli_logged_in {
            if usage_out.auth_error && !has_valid_refresh {
                AuthState::SessionExpired
            } else if usage_out.proxy_error {
                AuthState::ProbeError {
                    transient: true,
                    proxy_error: true,
                }
            } else if creds.exists && creds.access_token_expired_at(now_utc) && has_valid_refresh {
                AuthState::TokenNeedsRefresh {
                    refresh_valid_until: creds.refresh_token_expires_at,
                }
            } else if usage_out.probe_error.is_some() && usage_out.transient {
                AuthState::ProbeError {
                    transient: true,
                    proxy_error: false,
                }
            } else {
                AuthState::Connected
            }
        } else if has_valid_refresh {
            AuthState::TokenNeedsRefresh {
                refresh_valid_until: creds.refresh_token_expires_at,
            }
        } else if creds.exists && creds.has_refresh_token && !has_valid_refresh {
            AuthState::SessionExpired
        } else {
            AuthState::SignedOut
        };

        let resolved_plan = sub
            .clone()
            .or(local_plan.clone())
            .or_else(|| effective_logged_in.then(|| "Claude Cuenta / API".to_string()));
        let base_note = if api_source.contains("managed key") && sub.is_none() {
            match resolved_plan.as_deref() {
                Some(p) => format!(
                    "{p} en web, pero este CLI usa Console Managed Key ({}). Si ves 'Credit balance is too low', entra con suscripción Pro en `claude auth login`.",
                    billing.as_deref().unwrap_or("API wallet")
                ),
                None => "CLI conectado con Console Managed Key (usa saldo API).".into(),
            }
        } else if matches!(auth_state, AuthState::TokenNeedsRefresh { .. }) {
            "Token de acceso pendiente de renovación automática; sesión de Claude vigente.".into()
        } else {
            match expires_short {
                Some(exp) => format!(
                    "Sesión Claude válida hasta {exp}. Desglose real de tokens por modelo abajo."
                ),
                None => "Desglose de uso por modelo (Opus / Fable / Sonnet / Haiku) y estado de suscripción."
                    .into(),
            }
        };
        let note = match usage_out.probe_error {
            Some(err) if usage_out.proxy_error => {
                Some(format!("Aviso /usage (proxy): {err}"))
            }
            Some(err) => Some(format!("Aviso /usage: {err}")),
            None => Some(base_note),
        };
        return AccountTelemetry {
            logged_in: effective_logged_in,
            account_label: if effective_logged_in {
                format!("Claude ({method})")
            } else if auth_state == AuthState::SessionExpired {
                "Sesión expirada".into()
            } else {
                "Sin sesión iniciada".into()
            },
            email,
            plan_label: resolved_plan,
            providers: Vec::new(),
            windows,
            models_usage,
            note,
            auth_state: Some(auth_state),
        };
    }

    let first = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Sin datos");
    let (transient, proxy_error, auth_error) = classify_probe_error(raw);
    if has_local_session {
        let auth_state = if !has_valid_access && has_valid_refresh {
            AuthState::TokenNeedsRefresh {
                refresh_valid_until: creds.refresh_token_expires_at,
            }
        } else {
            AuthState::ProbeError {
                transient: transient || !auth_error,
                proxy_error,
            }
        };
        return AccountTelemetry {
            logged_in: true,
            account_label: "Claude (claude.ai)".into(),
            email: meta_email,
            plan_label: local_plan,
            providers: Vec::new(),
            windows,
            models_usage,
            note: Some(first.to_string()),
            auth_state: Some(auth_state),
        };
    }
    let auth_state = if auth_error {
        AuthState::SessionExpired
    } else if !cli_installed {
        AuthState::CliUnavailable
    } else {
        AuthState::ProbeError {
            transient,
            proxy_error,
        }
    };
    AccountTelemetry {
        logged_in: false,
        account_label: first.to_string(),
        email: meta_email,
        plan_label: local_plan,
        windows,
        models_usage,
        note: Some(first.to_string()),
        auth_state: Some(auth_state),
        ..Default::default()
    }
}

fn inspect_claude(kind: AgentKind, profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    let now_utc = chrono::Utc::now().timestamp();
    let home = claude_home_dir(profile);
    // Inspección local primero (0 ms I/O): `.claude.json` + `.credentials.json` + caché/JSONL.
    let (meta_email, meta_plan, billing) = home
        .as_deref()
        .map(read_claude_local_meta)
        .unwrap_or((None, None, None));
    let creds_before = home
        .as_deref()
        .map(read_claude_credentials_state)
        .unwrap_or_default();
    let models_usage = home
        .as_deref()
        .map(read_claude_recent_model_usage)
        .unwrap_or_default();
    let cached_windows = read_claude_quota_windows(home.as_deref(), profile);
    let cli_installed = crate::updater::is_engine_cli_installed(AgentKind::ClaudeCode);

    let Some(lock) = acquire_claude_probe_lock(profile) else {
        return resolve_claude_telemetry_from_probe(
            Err("Sonda de Claude en curso en otro proceso (locked)"),
            &creds_before,
            meta_email,
            meta_plan,
            billing,
            cached_windows,
            ClaudeUsageFetchOutcome {
                skipped: true,
                ..Default::default()
            },
            models_usage,
            cli_installed,
            now_utc,
        );
    };

    let status_res = run_hidden_status(kind, profile, proxy);
    let creds_after_status = home
        .as_deref()
        .map(read_claude_credentials_state)
        .unwrap_or(creds_before);
    let cli_confirmed_logged_in = status_res.as_ref().ok().is_some_and(|raw| {
        serde_json::from_str::<serde_json::Value>(raw.trim())
            .ok()
            .and_then(|v| v.get("loggedIn")?.as_bool())
            .unwrap_or(false)
    });

    let usage_out = if cli_confirmed_logged_in {
        fetch_claude_usage_windows_locked(profile, proxy, &creds_after_status, true, &lock)
    } else {
        ClaudeUsageFetchOutcome {
            skipped: true,
            ..Default::default()
        }
    };
    let creds_final = home
        .as_deref()
        .map(read_claude_credentials_state)
        .unwrap_or(creds_after_status);
    drop(lock);

    resolve_claude_telemetry_from_probe(
        status_res.as_deref().map_err(String::as_str),
        &creds_final,
        meta_email,
        meta_plan,
        billing,
        cached_windows,
        usage_out,
        models_usage,
        cli_installed,
        chrono::Utc::now().timestamp(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_codex_telemetry_from_probe(
    status_res: Result<&str, &str>,
    has_local_tokens: bool,
    jwt_email: Option<String>,
    jwt_plan: Option<String>,
    plan_label: Option<String>,
    windows: Vec<PlanQuotaWindow>,
    note: Option<String>,
    models_usage: Vec<ModelTokenStat>,
    cli_installed: bool,
) -> AccountTelemetry {
    let (logged_in, label, auth_state, probe_note) = match status_res {
        Ok(status_txt) => {
            let (cli_logged_in, summary_line) = parse_codex_login_status(status_txt);
            let low = status_txt.to_ascii_lowercase();
            let explicitly_signed_out =
                low.contains("not logged in") || low.contains("logged out");
            if cli_logged_in {
                (
                    true,
                    "ChatGPT / Codex".to_string(),
                    AuthState::Connected,
                    None,
                )
            } else if explicitly_signed_out {
                (
                    false,
                    summary_line.unwrap_or_else(|| "Sin sesión iniciada".into()),
                    AuthState::SignedOut,
                    None,
                )
            } else if has_local_tokens {
                let (_, proxy_error, _) = classify_probe_error(status_txt);
                (
                    true,
                    "ChatGPT / Codex".to_string(),
                    AuthState::ProbeError {
                        transient: true,
                        proxy_error,
                    },
                    summary_line,
                )
            } else {
                (
                    false,
                    summary_line.unwrap_or_else(|| "Sesión sin comprobar".into()),
                    if cli_installed {
                        AuthState::SignedOut
                    } else {
                        AuthState::CliUnavailable
                    },
                    None,
                )
            }
        }
        Err(err) => {
            let (transient, proxy_error, _) = classify_probe_error(err);
            if has_local_tokens {
                (
                    true,
                    "ChatGPT / Codex".to_string(),
                    AuthState::ProbeError {
                        transient: true,
                        proxy_error,
                    },
                    Some("Codex CLI tardó en responder; usando sesión local de auth.json.".into()),
                )
            } else if !cli_installed {
                (
                    false,
                    "Codex CLI no encontrado".to_string(),
                    AuthState::CliUnavailable,
                    Some(err.to_string()),
                )
            } else {
                (
                    false,
                    "Sesión sin comprobar".to_string(),
                    AuthState::ProbeError {
                        transient,
                        proxy_error,
                    },
                    Some(err.to_string()),
                )
            }
        }
    };

    let resolved_plan = plan_label.or(jwt_plan);
    let resolved_note = note.or(probe_note).or_else(|| {
        if windows.is_empty() {
            Some("Usa Codex al menos una vez para ver sus barras de cuota 5h/7d.".into())
        } else {
            None
        }
    });
    AccountTelemetry {
        logged_in,
        account_label: label,
        email: jwt_email,
        plan_label: resolved_plan,
        providers: Vec::new(),
        windows,
        models_usage,
        note: resolved_note,
        auth_state: Some(auth_state),
    }
}

fn inspect_codex(kind: AgentKind, profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    let home_opt = codex_home_dir(profile);
    let has_local_tokens = home_opt.as_deref().is_some_and(codex_auth_has_tokens);
    let (jwt_email, jwt_plan) = home_opt
        .as_deref()
        .map(read_codex_auth_meta)
        .unwrap_or((None, None));
    let (plan_label, windows, note, models_usage) = home_opt
        .as_deref()
        .map(read_codex_quota_and_models_from_dir)
        .unwrap_or((None, Vec::new(), None, Vec::new()));
    let cli_installed = crate::updater::is_engine_cli_installed(AgentKind::CodexCli);
    let status_res = run_hidden_status(kind, profile, proxy);

    resolve_codex_telemetry_from_probe(
        status_res.as_deref().map_err(String::as_str),
        has_local_tokens,
        jwt_email,
        jwt_plan,
        plan_label,
        windows,
        note,
        models_usage,
        cli_installed,
    )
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
        let cli_installed = crate::updater::is_engine_cli_installed(AgentKind::Antigravity);
        return AccountTelemetry {
            account_label: if cli_installed {
                "Sin sesión".into()
            } else {
                "Antigravity CLI no encontrado".into()
            },
            note: Some("Pulsa Entrar para conectar tu cuenta de Google.".into()),
            auth_state: Some(if cli_installed {
                AuthState::SignedOut
            } else {
                AuthState::CliUnavailable
            }),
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
            .then(|| "Antigravity no devolvió cuotas en agy usage.".into()),
        windows,
        models_usage: agy_models,
        auth_state: Some(AuthState::Connected),
    }
}

fn inspect_opencode(profile: Option<&str>, proxy: Option<&str>) -> AccountTelemetry {
    let providers = crate::models::read_opencode_connected_providers();
    let models_usage = read_opencode_stats_7d(profile, proxy);
    let has_copilot_auth = providers.iter().any(|p| p == "github-copilot");
    let n = providers.len();
    let (plan_label, extra_note) = if has_copilot_auth {
        (
            Some(if n > 1 {
                format!("OpenCode + Copilot · {n} APIs")
            } else {
                "OpenCode + Copilot".into()
            }),
            "Estadísticas locales de 7 días (`opencode stats`), GitHub Copilot conectado y OpenRouter :free."
                .into(),
        )
    } else {
        (
            Some(if n > 0 {
                format!("OpenCode + {n} APIs")
            } else {
                "OpenCode Free".into()
            }),
            "Estadísticas locales de 7 días (`opencode stats`) + OpenRouter :free. xAI Grok no tiene API directa gratis."
                .into(),
        )
    };
    let cli_ready = crate::updater::is_engine_cli_installed(AgentKind::OpenCode);
    let logged_in = !providers.is_empty() || cli_ready;
    AccountTelemetry {
        logged_in,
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
        windows: Vec::new(),
        models_usage,
        note: Some(extra_note),
        auth_state: Some(if logged_in {
            AuthState::Connected
        } else {
            AuthState::CliUnavailable
        }),
    }
}
