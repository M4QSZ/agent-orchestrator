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
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use super::releases::UpdateInfo;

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
            clear_macos_quarantine(&app_bundle);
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
        let exe_str = exe.to_string_lossy().replace('\'', "''");
        let script = format!(
            "while (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{ Start-Sleep -Milliseconds 150 }}; Start-Sleep -Milliseconds 250; Start-Process -FilePath '{exe_str}'"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map_err(|e| format!("No se pudo relanzar Cockpit: {e}"))?;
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

pub(super) fn is_allowed_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://github.com/")
        || trimmed.starts_with("https://objects.githubusercontent.com/")
        || trimmed.starts_with("https://release-assets.githubusercontent.com/")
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

fn run_hidden(cmd: &mut Command) -> Result<std::process::Output, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output().map_err(|e| e.to_string())
}

fn clear_macos_quarantine(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("xattr");
        cmd.args(["-dr", "com.apple.quarantine"]).arg(path);
        let _ = run_hidden(&mut cmd);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
    }
}

#[cfg(target_os = "macos")]
fn find_mac_app_bundle(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name()?.to_string_lossy();
            if name.ends_with(".app")
                && path.join("Contents").join("MacOS").join("Cockpit").is_file()
            {
                return Some(path);
            }
            if let Some(found) = find_mac_app_bundle(&path, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn find_binary_dir(dir: &Path, bin_name: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    if dir.join(bin_name).is_file() {
        return Some(dir.to_path_buf());
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(found) = find_binary_dir(&path, bin_name, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

fn locate_staged_payload(extracted_dir: &Path) -> Result<(PathBuf, bool), String> {
    #[cfg(target_os = "macos")]
    {
        if let Some(app) = find_mac_app_bundle(extracted_dir, 4) {
            return Ok((app, true));
        }
        if let Some(dir) = find_binary_dir(extracted_dir, "orchestrator-ui", 4) {
            return Ok((dir, false));
        }
        Err("El paquete de macOS no contiene `Cockpit.app` ni `orchestrator-ui`.".into())
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = find_binary_dir(extracted_dir, "orchestrator-ui.exe", 4) {
            return Ok((dir, false));
        }
        if let Some(dir) = find_binary_dir(extracted_dir, "Cockpit.exe", 4) {
            return Ok((dir, false));
        }
        Err("El paquete de Windows no contiene `orchestrator-ui.exe`.".into())
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(dir) = find_binary_dir(extracted_dir, "orchestrator-ui", 4) {
            return Ok((dir, false));
        }
        Err("El paquete de Linux no contiene `orchestrator-ui`.".into())
    }
}

fn extract_archive(archive_path: &Path, extracted_dir: &Path) -> Result<(), String> {
    let lower = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    fs::create_dir_all(extracted_dir).map_err(|e| format!("mkdir extracted: {e}"))?;

    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let mut cmd = Command::new("tar");
        cmd.arg("-xzf").arg(archive_path).arg("-C").arg(extracted_dir);
        let out = run_hidden(&mut cmd).map_err(|e| format!("tar -xzf falló: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "tar -xzf falló: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        return Ok(());
    }

    if lower.ends_with(".zip") {
        // Windows 10/11, macOS y Linux modernos incluyen `tar` (bsdtar) que extrae `.zip` rápido.
        let mut tar_cmd = Command::new("tar");
        tar_cmd
            .arg("-xf")
            .arg(archive_path)
            .arg("-C")
            .arg(extracted_dir);
        if let Ok(out) = run_hidden(&mut tar_cmd)
            && out.status.success()
        {
            return Ok(());
        }
        #[cfg(windows)]
        {
            let src = archive_path.to_string_lossy().replace('\'', "''");
            let dst = extracted_dir.to_string_lossy().replace('\'', "''");
            let mut ps = Command::new("powershell");
            ps.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("Expand-Archive -LiteralPath '{src}' -DestinationPath '{dst}' -Force"),
            ]);
            let out = run_hidden(&mut ps).map_err(|e| format!("Expand-Archive falló: {e}"))?;
            if out.status.success() {
                return Ok(());
            }
            return Err(format!(
                "No se pudo descomprimir .zip: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        #[cfg(not(windows))]
        {
            let mut unzip = Command::new("unzip");
            unzip
                .arg("-oq")
                .arg(archive_path)
                .arg("-d")
                .arg(extracted_dir);
            let out = run_hidden(&mut unzip).map_err(|e| format!("unzip falló: {e}"))?;
            if out.status.success() {
                return Ok(());
            }
            return Err(format!(
                "No se pudo descomprimir .zip: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }

    if lower.ends_with(".exe") {
        let dest = extracted_dir.join("orchestrator-ui.exe");
        fs::copy(archive_path, &dest).map_err(|e| format!("copy exe: {e}"))?;
        return Ok(());
    }

    Err(format!("Formato de actualización no soportado: {lower}"))
}

fn prune_other_staged_versions(root: &Path, keep_folder: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() && name.starts_with('v') && name != keep_folder {
            let _ = fs::remove_dir_all(&path);
        } else if path.is_file() && name.starts_with("cockpit-updater.") {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Descarga y prepara (extrae + valida) una release de GitHub lista para aplicar al reiniciar.
/// Es idempotente: si esa versión ya fue descargada y validada previamente, la reutiliza al instante.
pub fn download_and_stage_release(update: &UpdateInfo) -> Result<StagedRelease, String> {
    let url = update
        .install_asset_url
        .as_deref()
        .or(update.asset_url.as_deref())
        .ok_or_else(|| "Esta versión no incluye paquete descargable para tu sistema.".to_string())?;
    if !is_allowed_release_url(url) {
        return Err("URL de actualización fuera de GitHub Releases bloqueada por seguridad.".into());
    }

    let ver_clean = sanitize_version_tag(&update.latest_version);
    let folder_name = format!("v{ver_clean}");
    let root = updates_root_dir();
    let version_dir = root.join(&folder_name);
    let extracted_dir = version_dir.join("extracted");
    let asset_name = update
        .install_asset_name
        .as_deref()
        .or_else(|| url.rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("cockpit-update.tar.gz");
    let safe_asset: String = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let archive_path = version_dir.join(if safe_asset.is_empty() {
        "cockpit-update.tar.gz".to_string()
    } else {
        safe_asset
    });

    // Reutilizar actualización ya descargada y validada (p.ej. descarga silenciosa en segundo plano).
    if extracted_dir.is_dir()
        && let Ok((payload_path, is_mac_app)) = locate_staged_payload(&extracted_dir)
    {
        clear_macos_quarantine(&payload_path);
        return Ok(StagedRelease {
            version: update.latest_version.clone(),
            archive_path,
            extracted_dir,
            payload_path,
            is_mac_app,
        });
    }

    fs::create_dir_all(&version_dir).map_err(|e| format!("mkdir updates: {e}"))?;
    let tmp_archive = version_dir.join(format!("download.{}.part", std::process::id()));
    let _ = fs::remove_file(&tmp_archive);

    let mut curl = Command::new("curl");
    curl.args([
        "-fSL",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "300",
        "-H",
        "User-Agent: Cockpit-Updater/1.0",
        "-o",
    ])
    .arg(&tmp_archive)
    .arg(url);

    let out = run_hidden(&mut curl).map_err(|e| format!("curl no disponible: {e}"))?;
    if !out.status.success() {
        let _ = fs::remove_file(&tmp_archive);
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Error descargando v{ver_clean}: {}", stderr.trim()));
    }
    let meta = fs::metadata(&tmp_archive).map_err(|e| format!("stat descarga: {e}"))?;
    if meta.len() < 100 * 1024 {
        let _ = fs::remove_file(&tmp_archive);
        return Err("El archivo descargado parece incompleto o corrupto.".into());
    }
    let _ = fs::remove_file(&archive_path);
    fs::rename(&tmp_archive, &archive_path).map_err(|e| format!("rename archivo: {e}"))?;

    if extracted_dir.exists() {
        let _ = fs::remove_dir_all(&extracted_dir);
    }
    extract_archive(&archive_path, &extracted_dir)?;
    let (payload_path, is_mac_app) = locate_staged_payload(&extracted_dir)?;
    clear_macos_quarantine(&payload_path);
    prune_other_staged_versions(&root, &folder_name);

    Ok(StagedRelease {
        version: update.latest_version.clone(),
        archive_path,
        extracted_dir,
        payload_path,
        is_mac_app,
    })
}

fn find_enclosing_mac_app(exe: &Path) -> Option<PathBuf> {
    for anc in exe.ancestors() {
        if anc
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".app"))
            && anc.join("Contents").join("MacOS").is_dir()
        {
            return Some(anc.to_path_buf());
        }
    }
    None
}

/// Lanza el proceso helper desacoplado (`--apply-release-update`) para reemplazar la app en disco
/// justo después de que la instancia actual cierre y relanzar automáticamente la versión nueva.
pub fn spawn_release_update_installer(staged: &StagedRelease) -> Result<PathBuf, String> {
    if !staged.payload_path.exists() {
        return Err("El paquete preparado ya no existe; vuelve a descargar.".into());
    }
    let current_exe =
        std::env::current_exe().map_err(|e| format!("No se pudo resolver current_exe: {e}"))?;
    let current_pid = std::process::id();

    let (target_path, exe_name, is_mac_app) = if cfg!(target_os = "macos")
        && staged.is_mac_app
        && let Some(app_bundle) = find_enclosing_mac_app(&current_exe)
    {
        (app_bundle, "Cockpit".to_string(), true)
    } else {
        let dir = current_exe
            .parent()
            .ok_or_else(|| "Ejecutable sin carpeta padre.".to_string())?
            .to_path_buf();
        let name = current_exe
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "orchestrator-ui.exe".into()
                } else {
                    "orchestrator-ui".into()
                }
            });
        (dir, name, false)
    };

    // Copiar el helper fuera del directorio que vamos a reemplazar (evita locks en Windows y
    // permite mover/reemplazar `Cockpit.app` en macOS sin borrar su propio binario en ejecución).
    let helper_dir = updates_root_dir();
    fs::create_dir_all(&helper_dir).map_err(|e| format!("mkdir helper dir: {e}"))?;
    let helper_ext = if cfg!(windows) { ".exe" } else { "" };
    let helper_exe = helper_dir.join(format!("cockpit-updater.{current_pid}{helper_ext}"));
    fs::copy(&current_exe, &helper_exe).map_err(|e| format!("copy updater helper: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&helper_exe, fs::Permissions::from_mode(0o755));
        clear_macos_quarantine(&helper_exe);
    }

    let mut cmd = Command::new(&helper_exe);
    cmd.arg("--apply-release-update")
        .arg("--source")
        .arg(&staged.payload_path)
        .arg("--target")
        .arg(&target_path)
        .arg("--exe-name")
        .arg(&exe_name)
        .arg("--pid")
        .arg(current_pid.to_string())
        .arg("--version")
        .arg(&staged.version);
    if is_mac_app {
        cmd.arg("--mac-app");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        if cmd.spawn().is_err() {
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
            cmd.spawn()
                .map_err(|e| format!("Falló lanzar actualizador: {e}"))?;
        }
    }
    #[cfg(not(windows))]
    {
        cmd.spawn()
            .map_err(|e| format!("Falló lanzar actualizador: {e}"))?;
    }

    Ok(crate::skills::app_data_dir().join("release-update.log"))
}

fn append_log(log_path: &Path, line: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{line}");
    }
}

fn wait_for_pid_exit(pid: u32, timeout: Duration, log_path: &Path) {
    if pid == 0 {
        return;
    }
    let target = Pid::from_u32(pid);
    let mut sys = System::new();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[target]),
            true,
            ProcessRefreshKind::nothing(),
        );
        if sys.process(target).is_none() {
            append_log(log_path, &format!("Parent PID {pid} exited cleanly."));
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    append_log(
        log_path,
        &format!("Parent PID {pid} still alive after {}s; forcing close.", timeout.as_secs()),
    );
    if let Some(p) = sys.process(target) {
        let _ = p.kill();
        std::thread::sleep(Duration::from_millis(600));
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("readdir {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let s = entry.path();
        let d = dst.join(entry.file_name());
        if s.is_dir() {
            copy_dir_recursive(&s, &d)?;
        } else {
            fs::copy(&s, &d).map_err(|e| format!("copy {} -> {}: {e}", s.display(), d.display()))?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn swap_mac_app_bundle(src_app: &Path, dst_app: &Path, log_path: &Path) -> Result<(), String> {
    let backup_app = dst_app.with_extension("app.bak");
    if backup_app.exists() {
        let _ = fs::remove_dir_all(&backup_app);
    }

    let direct_attempt = (|| -> Result<(), String> {
        if dst_app.exists() {
            fs::rename(dst_app, &backup_app).map_err(|e| format!("rename old app: {e}"))?;
        }
        if fs::rename(src_app, dst_app).is_err() {
            // Cross-device fallback (e.g. different APFS volume): use `ditto` to preserve symlinks & signatures.
            let mut ditto = Command::new("ditto");
            ditto.arg(src_app).arg(dst_app);
            let out = run_hidden(&mut ditto).map_err(|e| format!("ditto failed: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "ditto failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        }
        Ok(())
    })();

    match direct_attempt {
        Ok(()) => {
            let _ = fs::remove_dir_all(&backup_app);
            clear_macos_quarantine(dst_app);
            append_log(log_path, &format!("Replaced macOS app bundle -> {}", dst_app.display()));
            Ok(())
        }
        Err(direct_err) => {
            append_log(
                log_path,
                &format!("Direct macOS bundle swap failed ({direct_err}); restoring backup / trying elevated swap..."),
            );
            if backup_app.exists() && !dst_app.exists() {
                let _ = fs::rename(&backup_app, dst_app);
            }
            let esc = |p: &Path| p.to_string_lossy().replace('\'', "'\\''");
            let shell_cmd = format!(
                "rm -rf '{bak}' && mv '{dst}' '{bak}' && ditto '{src}' '{dst}' && (xattr -dr com.apple.quarantine '{dst}' || true) && rm -rf '{bak}'",
                src = esc(src_app),
                dst = esc(dst_app),
                bak = esc(&backup_app),
            );
            let apple_script = format!(
                "do shell script \"{}\" with administrator privileges",
                shell_cmd.replace('\\', "\\\\").replace('"', "\\\"")
            );
            let mut osa = Command::new("osascript");
            osa.args(["-e", &apple_script]);
            let out = run_hidden(&mut osa).map_err(|e| format!("osascript failed: {e}"))?;
            if out.status.success() {
                append_log(log_path, "Elevated macOS bundle swap succeeded.");
                Ok(())
            } else {
                Err(format!(
                    "No se pudo reemplazar {}: {}",
                    dst_app.display(),
                    String::from_utf8_lossy(&out.stderr).trim()
                ))
            }
        }
    }
}

fn swap_binary_dir(
    src_dir: &Path,
    dst_dir: &Path,
    exe_name: &str,
    log_path: &Path,
) -> Result<PathBuf, String> {
    let default_bin = if cfg!(windows) {
        "orchestrator-ui.exe"
    } else {
        "orchestrator-ui"
    };
    let src_bin = if src_dir.join(default_bin).is_file() {
        src_dir.join(default_bin)
    } else if src_dir.join(exe_name).is_file() {
        src_dir.join(exe_name)
    } else {
        return Err(format!("No se encontró `{default_bin}` en {}", src_dir.display()));
    };

    let primary_dst = dst_dir.join(exe_name);
    let backup_dst = dst_dir.join(format!("{exe_name}.old"));
    let _ = fs::remove_file(&backup_dst);
    let had_old = primary_dst.exists();
    if had_old {
        fs::rename(&primary_dst, &backup_dst).map_err(|e| format!("rename old exe: {e}"))?;
    }
    if let Err(e) = fs::copy(&src_bin, &primary_dst) {
        if had_old && backup_dst.exists() && !primary_dst.exists() {
            let _ = fs::rename(&backup_dst, &primary_dst);
        }
        return Err(format!("copy new exe: {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&primary_dst, fs::Permissions::from_mode(0o755));
    }
    let _ = fs::remove_file(&backup_dst);
    append_log(log_path, &format!("Replaced binary -> {}", primary_dst.display()));

    // Si existe alias `Cockpit.exe` o `orchestrator-ui.exe` adicional en el mismo directorio, sincronizarlo.
    #[cfg(windows)]
    {
        for alias in ["orchestrator-ui.exe", "Cockpit.exe"] {
            if !alias.eq_ignore_ascii_case(exe_name) {
                let alias_path = dst_dir.join(alias);
                if alias_path.is_file() {
                    let _ = fs::copy(&primary_dst, &alias_path);
                }
            }
        }
        // Sincronizar también `cockpit-mcp.exe` estable en `%LOCALAPPDATA%\agent-orchestrator\bin`.
        let stable_mcp = crate::bridges::stable_cockpit_mcp_target();
        if let Some(parent) = stable_mcp.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mcp_old = stable_mcp.with_extension("old.exe");
        let _ = fs::remove_file(&mcp_old);
        if stable_mcp.is_file() {
            let _ = fs::rename(&stable_mcp, &mcp_old);
        }
        let _ = fs::copy(&primary_dst, &stable_mcp);
        let _ = fs::remove_file(&mcp_old);
    }

    // Copiar archivos auxiliares (`scripts/`, `AGENTS.md`, `docs/`) si vienen en el paquete.
    let src_scripts = src_dir.join("scripts");
    if src_scripts.is_dir() {
        let _ = copy_dir_recursive(&src_scripts, &dst_dir.join("scripts"));
    }
    let src_agents = src_dir.join("AGENTS.md");
    if src_agents.is_file() {
        let _ = fs::copy(&src_agents, dst_dir.join("AGENTS.md"));
    }
    let src_docs = src_dir.join("docs");
    if src_docs.is_dir() {
        let _ = copy_dir_recursive(&src_docs, &dst_dir.join("docs"));
    }

    Ok(primary_dst)
}

/// Punto de entrada CLI para `--apply-release-update` (ejecutado por el helper desacoplado).
pub fn run_apply_release_update_cli(args: &[String]) -> i32 {
    let mut source: Option<PathBuf> = None;
    let mut target: Option<PathBuf> = None;
    let mut exe_name = if cfg!(windows) {
        "orchestrator-ui.exe".to_string()
    } else {
        "orchestrator-ui".to_string()
    };
    let mut parent_pid: u32 = 0;
    let mut version = String::new();
    let mut is_mac_app = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--source" => {
                i += 1;
                source = args.get(i).map(PathBuf::from);
            }
            "--target" => {
                i += 1;
                target = args.get(i).map(PathBuf::from);
            }
            "--exe-name" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    exe_name = v.clone();
                }
            }
            "--pid" => {
                i += 1;
                parent_pid = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "--version" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    version = v.clone();
                }
            }
            "--mac-app" => is_mac_app = true,
            _ => {}
        }
        i += 1;
    }

    let log_path = crate::skills::app_data_dir().join("release-update.log");
    let now = chrono::Local::now().to_rfc3339();
    let _ = fs::write(
        &log_path,
        format!("=== Cockpit OTA Release Update v{version} started {now} ===\n"),
    );

    let (Some(src), Some(dst)) = (source, target) else {
        append_log(&log_path, "ERROR: missing --source or --target.");
        return 2;
    };
    append_log(
        &log_path,
        &format!(
            "source={} target={} pid={} mac_app={}",
            src.display(),
            dst.display(),
            parent_pid,
            is_mac_app
        ),
    );

    wait_for_pid_exit(parent_pid, Duration::from_secs(20), &log_path);
    std::thread::sleep(Duration::from_millis(400));

    #[cfg(target_os = "macos")]
    if is_mac_app {
        if let Err(e) = swap_mac_app_bundle(&src, &dst, &log_path) {
            append_log(&log_path, &format!("ERROR: {e}"));
            return 1;
        }
        append_log(&log_path, &format!("Launching {} via open -n...", dst.display()));
        let _ = Command::new("open")
            .arg("-n")
            .arg(&dst)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        append_log(&log_path, "=== Cockpit OTA Release Update completed ===");
        return 0;
    }

    let _ = is_mac_app;
    match swap_binary_dir(&src, &dst, &exe_name, &log_path) {
        Ok(launch_exe) => {
            append_log(&log_path, &format!("Launching updated Cockpit: {}", launch_exe.display()));
            let mut launch = Command::new(&launch_exe);
            launch
                .current_dir(&dst)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                launch.creation_flags(0x0000_0200);
            }
            if let Err(e) = launch.spawn() {
                append_log(&log_path, &format!("Failed launching updated binary: {e}"));
            }
            append_log(&log_path, "=== Cockpit OTA Release Update completed ===");
            0
        }
        Err(e) => {
            append_log(&log_path, &format!("ERROR: {e}"));
            1
        }
    }
}
