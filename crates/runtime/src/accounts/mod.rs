//! Gestión multi-cuenta, autenticación silenciosa y telemetría local de planes/cuotas.
//!
//! - **Claude Code**: lee su sesión desde `CLAUDE_CONFIG_DIR` y uso local JSONL (`~/.claude/projects/`).
//! - **Codex CLI**: lee su sesión desde `CODEX_HOME` y extrae `rate_limits` de sesiones JSONL.
//! - **Antigravity**: consulta modelos y ventanas de cuota por familia mediante `agy`.
//! - **OpenCode**: consulta proveedores conectados y estadísticas locales de 7 días (`opencode stats`).

mod agy;
mod agy_auth;
mod auth;
mod claude;
mod codex;
mod health;
mod inspect;
mod opencode;
mod pricing;
mod profiles;
mod types;
mod usage_summary;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_usage;

/// `curl.exe` viene preinstalado en Windows 10+; Linux y macOS exponen `curl`.
#[allow(dead_code)]
#[cfg(windows)]
pub(crate) const CURL_BIN: &str = "curl.exe";
#[allow(dead_code)]
#[cfg(not(windows))]
pub(crate) const CURL_BIN: &str = "curl";

pub use agy::{
    agy_quota_remaining_for_model, agy_quota_windows_for_model, invalidate_agy_all_caches,
    invalidate_agy_models_cache, invalidate_agy_quota_cache,
};
pub use agy_auth::{
    AgyLoginPhase, AgyLoginStatus, agy_login_status, cancel_agy_login,
    detect_clipboard_agy_auth_code, extract_agy_auth_code, request_agy_code_entry,
    submit_agy_login_code,
};
pub use auth::{
    EngineLoginPhase, EngineLoginStatus, account_status, cancel_engine_login,
    disconnect_opencode_provider, engine_login_status, extract_device_code, extract_oauth_url,
    inspect_github_user, logout_account, open_login, open_login_device_auth,
    open_login_with_switch, setup_free_opencode_zero_config,
};
pub use claude::{
    ClaudeCredentialsState, claude_quota_windows_for_model, read_claude_credentials_state,
    record_claude_quota_summary, upsert_claude_quota_window,
};
pub use codex::{read_codex_quota_and_models_from_dir, read_codex_quota_from_dir};
pub use health::{preflight_engine_health, sanitize_legacy_usage_stats_from_events};
pub use inspect::inspect_account_and_plan;
pub use opencode::{parse_opencode_stats_json, parse_opencode_stats_output};
pub use pricing::{
    api_rates_per_1m, append_usage_event, append_usage_event_to, classify_task_category,
    estimate_api_cost_usd, estimate_cache_saved_usd, is_free_model_label, load_usage_events,
    load_usage_events_from, load_usage_stats, save_usage_stats,
};
pub(crate) use profiles::{apply_proxy_env, run_command_output_timeout};
pub use profiles::{
    create_profile, delete_profile, effective_proxy_for, env_for, list_profiles, profile_dir,
    supports_profiles,
};
pub use types::{
    AccountTelemetry, AuthState, EnginePreflight, ModelTokenStat, PeerStatsSnapshot,
    PersistedModelUsage, PlanQuotaWindow, UsageCategoryRow, UsageEvent, UsagePeriod,
    UsagePeriodModelRow, UsagePeriodSummary, UsageProjectRow, normalize_expired_quota_windows,
};
pub use usage_summary::summarize_usage_period;
