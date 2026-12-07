//! Actualizador (GitHub Releases) y configuración inicial en 1 clic de motores CLI ($0 / 0-GPU).
//!
//! - `check_github_release`: consulta la última versión publicada vía `curl` (sin crates TLS extra,
//!   con `CREATE_NO_WINDOW` en Windows y detección automática de instaladores Windows/macOS/Linux).
//! - `inspect_onboarding_status`: detecta qué CLIs (`agy`, `claude`, `codex`, `opencode`) están listos.
//! - `launch_agy_google_login`: prepara `agy` y abre el inicio de sesión de Google sin mostrar consola.

mod onboarding;
mod ota;
mod releases;
mod self_update;

#[cfg(test)]
mod tests;

pub use onboarding::{
    OnboardingStatus, ensure_engine_installed, ensure_uv_installed, inspect_onboarding_status,
    is_engine_cli_installed, launch_agy_google_login,
};
pub use ota::{
    StagedRelease, auto_update_enabled, download_and_stage_release, is_packaged_install,
    run_apply_release_update_cli, set_auto_update_enabled, spawn_release_update_installer,
};
pub use releases::{UpdateInfo, check_github_release, is_newer_semver};
pub use self_update::{SelfUpdateOpts, run_self_update_cli, spawn_detached_self_update};

/// Versión actual compilada del paquete.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Repositorio GitHub por defecto para comprobar actualizaciones.
/// Puede sobreescribirse en compilación (`COCKPIT_REPO_SLUG`) o en ejecución (`COCKPIT_UPDATE_REPO`).
pub const REPO_SLUG: &str = match option_env!("COCKPIT_REPO_SLUG") {
    Some(slug) => slug,
    None => "M4QSZ/agent-orchestrator",
};
