//! Auto-actualizador OTA in-app desde GitHub Releases (macOS `.app`, Windows `.zip`, Linux `.tar.gz`).
//!
//! Flujo seguro y sin dependencias TLS extra:
//! 1. Descarga el archivo oficial de GitHub Releases en `<app_data_dir>/updates/v<ver>/`.
//! 2. Descomprime y valida que el payload contenga un binario/bundle válido (`Cockpit.app` o `orchestrator-ui`).
//! 3. Copia el ejecutable actual a un helper fuera de la carpeta de instalación y lanza
//!    `--apply-release-update` desacoplado.
//! 4. Cuando la GUI se cierra, el helper reemplaza atómicamente la instalación (con rollback ante error,
//!    limpieza de `com.apple.quarantine` y elevación AppleScript en macOS si `/Applications` no es escribible)
//!    y relanza Cockpit automáticamente.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::releases::{UpdateInfo, configured_repo_slug};

mod apply;
mod archive;
mod installer;
mod macos;
mod stage;
mod swap;
#[cfg(test)]
mod unit_tests;
mod verify;

#[cfg(test)]
use apply::{
    cleanup_applied_staged_version_dir,
    validate_exe_name,
    validate_update_source_in,
    validate_update_target,
};
pub use apply::run_apply_release_update_cli;
use archive::{extract_archive, locate_staged_payload, verify_extracted_tree_confined};
pub use installer::{spawn_release_update_installer, spawn_release_update_installer_on_exit};
use installer::wait_for_pid_exit;
#[cfg(all(test, target_os = "macos"))]
use macos::{
    mac_plist_value,
    mac_requirement,
    verify_macos_codesign,
};
#[cfg(test)]
use macos::parse_keychain_cert_sha1;
#[cfg(target_os = "macos")]
pub(in crate::updater) use macos::{
    mac_bundle_executable,
    stage_mac_rebuild,
};
use macos::clear_macos_quarantine;
#[cfg(target_os = "macos")]
use macos::{find_mac_app_bundle, swap_mac_app_bundle};
pub use stage::download_and_stage_release;
#[cfg(all(test, unix))]
use swap::copy_dir_recursive;
#[cfg(test)]
use swap::swap_binary_dir_with_targets;
use swap::swap_binary_dir;
pub(in crate::updater) use verify::{is_allowed_release_url, verify_archive_sha256};
use verify::{
    constant_time_hex_eq,
    fetch_release_expected_sha256,
    read_verified_digest_marker,
    sha256_file_hex,
    write_verified_digest_marker,
};
#[cfg(test)]
pub(in crate::updater) use verify::parse_sha256_for_asset;

const VERIFIED_DIGEST_MARKER: &str = ".verified.sha256";
const MAX_ARCHIVE_ENTRIES: usize = 50_000;
const MAX_ARCHIVE_UNCOMPRESSED_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedRelease {
    pub version: String,
    pub archive_path: PathBuf,
    pub extracted_dir: PathBuf,
    pub payload_path: PathBuf,
    pub is_mac_app: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UpdaterPrefs {
    #[serde(default = "default_auto_update")]
    auto_update_enabled: bool,
}

fn default_auto_update() -> bool {
    true
}

impl Default for UpdaterPrefs {
    fn default() -> Self {
        Self {
            auto_update_enabled: true,
        }
    }
}

fn prefs_path() -> PathBuf {
    crate::skills::app_data_dir().join("updater_prefs.json")
}

/// Indica si el usuario tiene activada la descarga automática en segundo plano de actualizaciones.
pub fn auto_update_enabled() -> bool {
    let path = prefs_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return true;
    };
    serde_json::from_str::<UpdaterPrefs>(&raw)
        .map(|p| p.auto_update_enabled)
        .unwrap_or(true)
}

/// Persiste la preferencia de auto-descarga de actualizaciones.
pub fn set_auto_update_enabled(enabled: bool) -> Result<(), String> {
    let path = prefs_path();
    let prefs = UpdaterPrefs {
        auto_update_enabled: enabled,
    };
    let bytes = serde_json::to_vec_pretty(&prefs).map_err(|e| e.to_string())?;
    crate::workspace_state::atomic_write_bytes(&path, &bytes)
}

/// Snapshot del binario actualmente en ejecución para detectar actualizaciones locales/externas en disco.
#[derive(Debug, Clone)]
pub struct ExecutableStamp {
    pub path: PathBuf,
    pub len: u64,
    pub modified: std::time::SystemTime,
}

/// Captura ruta, tamaño y fecha de modificación del ejecutable actual al arrancar Cockpit.
pub fn capture_running_exe_stamp() -> Option<ExecutableStamp> {
    let path = std::env::current_exe().ok()?;
    let meta = fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    Some(ExecutableStamp {
        path,
        len: meta.len(),
        modified,
    })
}

/// Comprueba si el binario en disco fue reemplazado desde el arranque (e.g. rebuild local o actualización externa).
/// Devuelve `Some((len, modified))` cuando el archivo cambió y supera 1 MB (evita lecturas a mitad de copia).
pub fn probe_running_exe_change(
    stamp: &ExecutableStamp,
) -> Option<(u64, std::time::SystemTime)> {
    let meta = fs::metadata(&stamp.path).ok()?;
    let len = meta.len();
    if len < 1_000_000 {
        return None;
    }
    let modified = meta.modified().ok()?;
    if len != stamp.len || modified != stamp.modified {
        Some((len, modified))
    } else {
        None
    }
}

/// Relanza Cockpit de forma desacoplada esperando a que el proceso actual termine limpiamente.
/// Usado cuando el binario/bundle en disco ya fue actualizado y el usuario pulsa "Reiniciar y actualizar".
pub fn spawn_relaunch_current_app() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let pid = std::process::id();

    #[cfg(target_os = "macos")]
    {
        // Si corre dentro de `<Algo>.app/Contents/MacOS/<bin>`, relanzar el `.app` bundle con `open -n`.
        let mac_app_bundle = exe
            .parent()
            .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("MacOS"))
            .and_then(|p| p.parent())
            .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("Contents"))
            .and_then(|p| p.parent())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".app"))
            })
            .map(Path::to_path_buf);

        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new("/bin/sh");
        if let Some(app_bundle) = mac_app_bundle {
            let _ = clear_macos_quarantine(&app_bundle);
            cmd.args([
                "-c",
                "while kill -0 \"$1\" 2>/dev/null; do sleep 0.15; done; sleep 0.25; open -n \"$2\"",
                "_",
                &pid.to_string(),
                &app_bundle.to_string_lossy(),
            ]);
        } else {
            cmd.args([
                "-c",
                "while kill -0 \"$1\" 2>/dev/null; do sleep 0.15; done; sleep 0.25; exec \"$2\"",
                "_",
                &pid.to_string(),
                &exe.to_string_lossy(),
            ]);
        }
        cmd.process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map_err(|e| format!("No se pudo relanzar Cockpit: {e}"))?;
        Ok(())
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        let exe_str = exe.to_string_lossy().replace('\'', "''");
        let script = format!(
            "$deadline = (Get-Date).AddSeconds(15); while ((Get-Process -Id {pid} -ErrorAction SilentlyContinue) -and (Get-Date) -lt $deadline) {{ Start-Sleep -Milliseconds 150 }}; Start-Sleep -Milliseconds 250; Start-Process -FilePath '{exe_str}'"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if cmd.spawn().is_err() {
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
            cmd.spawn()
                .map_err(|e| format!("No se pudo relanzar Cockpit: {e}"))?;
        }
        Ok(())
    }

    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            "while kill -0 \"$1\" 2>/dev/null; do sleep 0.15; done; sleep 0.25; exec \"$2\"",
            "_",
            &pid.to_string(),
            &exe.to_string_lossy(),
        ])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        cmd.spawn()
            .map_err(|e| format!("No se pudo relanzar Cockpit: {e}"))?;
        Ok(())
    }
}

/// Devuelve `true` cuando Cockpit corre desde una instalación empaquetada (`/Applications/Cockpit.app`,
/// zip portable, etc.) y `false` cuando corre desde `target/debug` o `target/release` de un repo fuente.
pub fn is_packaged_install() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    !is_dev_cargo_exe(&exe)
}

pub(super) fn is_dev_cargo_exe(exe: &Path) -> bool {
    let Some(parent) = exe.parent() else {
        return false;
    };
    let profile_dir = parent
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if profile_dir != "debug" && profile_dir != "release" {
        return false;
    }
    let Some(target_dir) = parent.parent() else {
        return false;
    };
    let is_target = target_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("target"));
    if !is_target {
        return false;
    }
    target_dir
        .parent()
        .is_some_and(|repo| repo.join("Cargo.toml").is_file())
}

fn sanitize_version_tag(version: &str) -> String {
    let clean: String = version
        .trim()
        .trim_start_matches('v')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if clean.is_empty() {
        "latest".into()
    } else {
        clean
    }
}

fn updates_root_dir() -> PathBuf {
    crate::skills::app_data_dir().join("updates")
}

fn hidden_command(program: &str) -> Command {
    let cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = cmd;
        command.creation_flags(0x0800_0000);
        command
    }
    #[cfg(not(windows))]
    cmd
}

fn run_hidden(cmd: &mut Command) -> Result<std::process::Output, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.output().map_err(|e| e.to_string())
}

fn append_log(log_path: &Path, line: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{line}");
    }
}

fn path_has_control_chars(path: &Path) -> bool {
    path.to_string_lossy().chars().any(|c| c.is_control())
}
