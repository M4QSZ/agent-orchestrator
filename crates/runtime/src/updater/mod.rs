//! Actualizador (GitHub Releases) y configuración inicial en 1 clic de motores CLI ($0 / 0-GPU).
//!
//! - `check_github_release`: consulta la última versión publicada vía `curl` (sin crates TLS extra,
//!   con `CREATE_NO_WINDOW` en Windows y detección automática de instaladores Windows/macOS/Linux).
//! - `inspect_onboarding_status`: detecta qué CLIs (`agy`, `claude`, `codex`, `opencode`) están listos.
//! - `launch_agy_google_login`: prepara `agy` y abre el inicio de sesión de Google sin mostrar consola.

mod changelog;
mod changelog_badges;
mod onboarding;
mod ota;
mod releases;
mod self_update;
mod whats_new;

#[cfg(test)]
mod tests;

pub use onboarding::{
    OnboardingStatus, ensure_engine_installed, ensure_uv_installed, inspect_onboarding_status,
    is_engine_cli_installed, launch_agy_google_login,
};
pub use ota::{
    ExecutableStamp, StagedRelease, auto_update_enabled, capture_running_exe_stamp,
    download_and_stage_release, is_packaged_install, probe_running_exe_change,
    run_apply_release_update_cli, set_auto_update_enabled, spawn_relaunch_current_app,
    spawn_release_update_installer, spawn_release_update_installer_on_exit,
};
pub use releases::{UpdateInfo, check_github_release, is_newer_semver};
pub use self_update::{
    SelfUpdateOpts, run_self_update_cli, spawn_detached_self_update,
    spawn_detached_self_update_with_launch,
};
pub use changelog::{RemoteReleaseHighlight, parse_remote_release_highlights};
pub use whats_new::{
    RELEASE_NOTES, ReleaseHighlight, ReleaseNotesEntry, current_release_notes,
    last_seen_version_path_in, live_current_release_highlights, load_last_seen_version,
    load_last_seen_version_in, mark_current_version_seen, mark_version_seen_in,
    recent_release_notes, should_show_whats_new, should_show_whats_new_in,
};

/// Versión actual compilada del paquete.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Repositorio GitHub por defecto para comprobar actualizaciones.
/// Puede sobreescribirse en compilación (`COCKPIT_REPO_SLUG`) o en ejecución (`COCKPIT_UPDATE_REPO`).
pub const REPO_SLUG: &str = match option_env!("COCKPIT_REPO_SLUG") {
    Some(slug) => slug,
    None => "M4QSZ/agent-orchestrator",
};
