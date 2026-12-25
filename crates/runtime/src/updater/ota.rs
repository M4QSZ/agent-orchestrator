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
use std::io::{Read as _, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::releases::{UpdateInfo, configured_repo_slug};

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

pub(super) fn is_allowed_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    let Ok(uri) = trimmed.parse::<hyper::Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("https") {
        return false;
    }
    let Some(authority) = uri.authority() else {
        return false;
    };
    // Reject embedded userinfo (`user:pass@host`) and non-HTTPS ports.
    if authority.as_str().contains('@') {
        return false;
    }
    if authority.port_u16().is_some_and(|p| p != 443) {
        return false;
    }
    let host = authority.host().to_ascii_lowercase();
    let path = uri.path();
    if !path.starts_with('/') || path.len() <= 1 {
        return false;
    }
    if path
        .split('/')
        .any(|seg| seg == ".." || seg == "." || seg.contains("%2e") || seg.contains("%2E"))
    {
        return false;
    }

    if host == "github.com" {
        let repo = configured_repo_slug();
        let expected_prefix = format!("/{}/releases/download/", repo.to_ascii_lowercase());
        let path_lower = path.to_ascii_lowercase();
        path_lower.starts_with(&expected_prefix) && path_lower.len() > expected_prefix.len()
    } else {
        host == "objects.githubusercontent.com" || host == "release-assets.githubusercontent.com"
    }
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn constant_time_hex_eq(a: &str, b: &str) -> bool {
    let a_low = a.trim().to_ascii_lowercase();
    let b_low = b.trim().to_ascii_lowercase();
    if !is_valid_sha256_hex(&a_low) || !is_valid_sha256_hex(&b_low) {
        return false;
    }
    let diff = a_low
        .as_bytes()
        .iter()
        .zip(b_low.as_bytes().iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

pub(super) fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(asset_name);
    let mut single_hash_only: Option<String> = None;
    let mut non_empty_lines = 0usize;

    for raw_line in sums_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        non_empty_lines += 1;
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if !is_valid_sha256_hex(hash) {
            continue;
        }
        if let Some(file_part) = parts.next() {
            let clean_name = file_part.trim_start_matches('*');
            let base = Path::new(clean_name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(clean_name);
            if base == target {
                return Some(hash.to_ascii_lowercase());
            }
        } else if non_empty_lines == 1 {
            single_hash_only = Some(hash.to_ascii_lowercase());
        }
    }
    if non_empty_lines == 1 {
        single_hash_only
    } else {
        None
    }
}

fn fetch_text_with_curl(url: &str) -> Option<String> {
    if !is_allowed_release_url(url) {
        return None;
    }
    let mut curl = Command::new("curl");
    curl.args([
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "-fsSL",
        "--connect-timeout",
        "8",
        "--max-time",
        "20",
        "-H",
        "User-Agent: Cockpit-Updater/1.0",
    ])
    .arg(url);
    let out = run_hidden(&mut curl).ok()?;
    if !out.status.success() || out.stdout.len() > 256 * 1024 {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn checksum_urls(asset_url: &str) -> Option<[String; 3]> {
    let (base_dir, _) = asset_url.rsplit_once('/')?;
    Some([
        format!("{asset_url}.sha256"),
        format!("{base_dir}/SHA256SUMS.txt"),
        format!("{base_dir}/SHA256SUMS"),
    ])
}

fn fetch_release_expected_sha256(asset_url: &str, asset_name: &str) -> Option<String> {
    checksum_urls(asset_url)?.into_iter().find_map(|url| {
        let text = fetch_text_with_curl(&url)?;
        parse_sha256_for_asset(&text, asset_name)
    })
}

#[test]
fn use_published_checksum_names_before_legacy_manifest() {
    let root = "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.91";
    let asset = format!("{root}/Cockpit-windows-x86_64.zip");
    assert_eq!(checksum_urls(&asset).unwrap(), [
        format!("{asset}.sha256"),
        format!("{root}/SHA256SUMS.txt"),
        format!("{root}/SHA256SUMS"),
    ]);
}

pub(super) fn verify_archive_sha256(
    archive_path: &Path,
    expected_hex: Option<&str>,
) -> Result<String, String> {
    let actual = sha256_file_hex(archive_path)?;
    if let Some(expected) = expected_hex
        && !constant_time_hex_eq(&actual, expected)
    {
        let _ = fs::remove_file(archive_path);
        return Err(format!(
            "Verificación SHA-256 falló para {}: se esperaba {}, se obtuvo {actual}.",
            archive_path.display(),
            expected.trim()
        ));
    }
    Ok(actual)
}

fn read_verified_digest_marker(version_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(version_dir.join(VERIFIED_DIGEST_MARKER)).ok()?;
    let trimmed = raw.trim().to_ascii_lowercase();
    is_valid_sha256_hex(&trimmed).then_some(trimmed)
}

fn write_verified_digest_marker(version_dir: &Path, sha256_hex: &str) -> Result<(), String> {
    crate::workspace_state::atomic_write_bytes(
        &version_dir.join(VERIFIED_DIGEST_MARKER),
        format!("{}\n", sha256_hex.to_ascii_lowercase()).as_bytes(),
    )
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

fn verify_macos_codesign(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("codesign");
        cmd.args(["--verify", "--deep", "--strict"]).arg(path);
        let out = run_hidden(&mut cmd)
            .map_err(|e| format!("No se pudo ejecutar codesign --verify: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Firma de código de macOS inválida para {} (quarantine no será removida): {}",
                path.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Ok(())
    }
}

/// Extrae el primer hash SHA-1 válido (40 hex) de `security find-certificate -Z`.
#[cfg(any(target_os = "macos", test))]
fn parse_keychain_cert_sha1(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some(rest) = line.trim().strip_prefix("SHA-1 hash:") {
            let hash = rest.trim();
            if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Some(hash.to_string());
            }
        }
    }
    None
}

// A changed code requirement makes an update a different app for macOS privacy.
// Compare the signed candidates, not the mutable name of a keychain entry.
#[cfg(target_os = "macos")]
fn mac_requirement(app: &Path) -> Result<Option<String>, String> {
    let mut cmd = Command::new("/usr/bin/codesign");
    cmd.args(["-dr", "-"]).arg(app);
    let out = run_hidden(&mut cmd)?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    if out.status.success() {
        for line in stderr.lines().chain(stdout.lines()).map(str::trim) {
            if line.starts_with("# designated => cdhash ") {
                return Ok(None);
            }
            if let Some(requirement) = line.strip_prefix("designated => ") {
                return Ok(Some(requirement.to_owned()));
            }
        }
    }
    Err(format!("No se pudo comprobar la identidad de {}", app.display()))
}

#[cfg(target_os = "macos")]
fn mac_plist_value(app: &Path, key: &str) -> Result<String, String> {
    let mut cmd = Command::new("/usr/bin/plutil");
    cmd.args(["-extract", key, "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"));
    let out = run_hidden(&mut cmd)?;
    if !out.status.success() {
        return Err(format!("Info.plist inválido ({key})"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(target_os = "macos")]
pub(super) fn mac_bundle_executable(bundle: &Path) -> Result<PathBuf, String> {
    let name = mac_plist_value(bundle, "CFBundleExecutable")?;
    if !name.eq_ignore_ascii_case("cockpit") {
        return Err("Ejecutable de Cockpit inválido.".into());
    }
    let dest = bundle.join("Contents/MacOS").join(name);
    if dest.is_symlink() || !dest.is_file() {
        return Err("Ejecutable de Cockpit no disponible.".into());
    }
    Ok(dest)
}

#[cfg(target_os = "macos")]
fn prepare_mac_identity(
    candidate: &Path,
    installed: &Path,
    log_path: &Path,
    rebuilt: bool,
) -> Result<(), String> {
    mac_bundle_executable(candidate)?;
    let incoming = mac_plist_value(candidate, "CFBundleIdentifier")?;
    let supported = |id: &str| matches!(id, "com.m4qsz.cockpit" | "com.cockpit.desktop");
    if !supported(&incoming) {
        return Err("Identificador de Cockpit inválido.".into());
    }
    let (target_id, old) = if installed.exists() {
        verify_macos_codesign(installed)?;
        let id = mac_plist_value(installed, "CFBundleIdentifier")?;
        if !supported(&id) {
            return Err("Identidad de instalación desconocida.".into());
        }
        (id, mac_requirement(installed)?)
    } else {
        (incoming.clone(), None)
    };

    if !rebuilt && incoming == target_id && old.is_some() && mac_requirement(candidate)? == old {
        return Ok(());
    }

    let cert_name = std::env::var("COCKPIT_SIGN_IDENTITY").unwrap_or_else(|_| "Cockpit Local Signer".into());
    let mut find = Command::new("/usr/bin/security");
    find.args(["find-certificate", "-a", "-c", &cert_name, "-Z"]);
    let cert = run_hidden(&mut find)
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| parse_keychain_cert_sha1(&String::from_utf8_lossy(&o.stdout)));
    if cert.is_none() && !rebuilt && old.is_none() && target_id == incoming {
        // An original distribution without a local identity can retain its verified signature.
        return verify_macos_codesign(candidate);
    }
    let sha1 =
        cert.ok_or_else(|| format!("Falta la identidad {cert_name}. Se conserva la app instalada."))?;
    if incoming != target_id {
        let mut change = Command::new("/usr/bin/plutil");
        change
            .args(["-replace", "CFBundleIdentifier", "-string", &target_id])
            .arg(candidate.join("Contents/Info.plist"));
        if !run_hidden(&mut change)?.status.success() {
            return Err("No se pudo conservar el identificador de la app.".into());
        }
    }
    let mut sign = Command::new("/usr/bin/codesign");
    sign.args(["--force", "--deep", "--sign", &sha1]).arg(candidate);
    let out = run_hidden(&mut sign)?;
    if !out.status.success() {
        return Err(format!(
            "No se cambió la app. Falló la firma: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    verify_macos_codesign(candidate)?;
    let new = mac_requirement(candidate)?;
    if new.is_none() || (old.is_some() && old != new) {
        return Err("La actualización cambiaría la identidad de macOS. Se conserva la app actual.".into());
    }
    append_log(
        log_path,
        &format!("macOS identity verified before replacement: {target_id}"),
    );
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn stage_mac_rebuild(installed: &Path, exe: &Path, log: &Path) -> Result<(), String> {
    let dir = tempfile::Builder::new()
        .prefix("cockpit-stage-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let candidate = dir.path().join("Cockpit.app");
    let mut copy = Command::new("/usr/bin/ditto");
    copy.arg(installed).arg(&candidate);
    if !run_hidden(&mut copy)?.status.success() {
        return Err("No se pudo preparar el paquete macOS.".into());
    }
    let dest = mac_bundle_executable(&candidate)?;
    fs::copy(exe, &dest).map_err(|e| e.to_string())?;
    if let Some(sibling_mcp) = exe
        .parent()
        .map(|p| p.join("cockpit-mcp"))
        .filter(|p| p.is_file())
    {
        let dest_mcp = dest.with_file_name("cockpit-mcp");
        fs::copy(&sibling_mcp, &dest_mcp).map_err(|e| format!("copy cockpit-mcp: {e}"))?;
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dest_mcp, fs::Permissions::from_mode(0o755));
    }
    if let Some(sibling_exec) = exe
        .parent()
        .map(|p| p.join("cockpit-exec"))
        .filter(|p| p.is_file())
    {
        let dest_exec = dest.with_file_name("cockpit-exec");
        fs::copy(&sibling_exec, &dest_exec).map_err(|e| format!("copy cockpit-exec: {e}"))?;
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dest_exec, fs::Permissions::from_mode(0o755));
    }
    prepare_mac_identity(&candidate, installed, log, true)?;
    swap_mac_app_bundle(&candidate, installed, log)
}

fn clear_macos_quarantine(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        verify_macos_codesign(path)?;
        let mut cmd = Command::new("xattr");
        cmd.args(["-dr", "com.apple.quarantine"]).arg(path);
        let _ = run_hidden(&mut cmd);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Ok(())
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

fn normalize_relative_entry_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.chars().any(|c| c.is_control())
    {
        return Err(format!("Ruta de archivo peligrosa en el paquete: `{raw}`"));
    }
    let normalized_slashes = raw.replace('\\', "/");
    let mut out = PathBuf::new();
    for comp in Path::new(&normalized_slashes).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Ruta de archivo fuera de destino en el paquete: `{raw}`"));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(format!("Entrada vacía inválida en el paquete: `{raw}`"));
    }
    Ok(out)
}

fn validate_symlink_target_confined(entry_rel: &Path, target_raw: &str) -> Result<(), String> {
    if target_raw.is_empty()
        || target_raw.starts_with('/')
        || target_raw.starts_with('\\')
        || target_raw.contains('\0')
        || target_raw.chars().any(|c| c.is_control())
    {
        return Err(format!(
            "Symlink absoluto o inválido en el paquete: `{}` -> `{target_raw}`",
            entry_rel.display()
        ));
    }
    let mut stack: Vec<std::ffi::OsString> = entry_rel
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_os_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let norm_target = target_raw.replace('\\', "/");
    for comp in Path::new(&norm_target).components() {
        match comp {
            Component::Normal(part) => stack.push(part.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                if stack.pop().is_none() {
                    return Err(format!(
                        "Symlink escapa del directorio de extracción: `{}` -> `{target_raw}`",
                        entry_rel.display()
                    ));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Symlink absoluto en el paquete: `{}` -> `{target_raw}`",
                    entry_rel.display()
                ));
            }
        }
    }
    Ok(())
}

fn validate_tar_archive_listing(archive_path: &Path) -> Result<(), String> {
    // First validate plain path names with `tar -tzf` (handles spaces in filenames reliably).
    let mut tz = Command::new("tar");
    tz.arg("-tzf").arg(archive_path);
    let tz_out = run_hidden(&mut tz).map_err(|e| format!("tar -tzf falló: {e}"))?;
    if !tz_out.status.success() {
        return Err(format!(
            "tar -tzf falló: {}",
            String::from_utf8_lossy(&tz_out.stderr).trim()
        ));
    }
    let tz_text = String::from_utf8_lossy(&tz_out.stdout);
    let mut count = 0usize;
    for raw_line in tz_text.lines() {
        let entry = raw_line.trim_end_matches('\r');
        if entry.is_empty() || entry == "." || entry == "./" {
            continue;
        }
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err("El archivo tar contiene demasiadas entradas.".into());
        }
        let cleaned = entry.trim_end_matches('/');
        if !cleaned.is_empty() && cleaned != "." {
            let _ = normalize_relative_entry_path(cleaned)?;
        }
    }

    // Also inspect verbose listing (`tar -tvzf`) to reject hardlinks, device nodes, and escaping symlinks.
    let mut tvz = Command::new("tar");
    tvz.arg("-tvzf").arg(archive_path);
    let tvz_out = run_hidden(&mut tvz).map_err(|e| format!("tar -tvzf falló: {e}"))?;
    if !tvz_out.status.success() {
        return Err(format!(
            "tar -tvzf falló: {}",
            String::from_utf8_lossy(&tvz_out.stderr).trim()
        ));
    }
    let tvz_text = String::from_utf8_lossy(&tvz_out.stdout);
    for raw_line in tvz_text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let first = line.as_bytes()[0] as char;
        match first {
            '-' | 'd' => {}
            'l' => {
                let Some((left, target)) = line.rsplit_once(" -> ") else {
                    return Err(format!("Entrada symlink malformada en tar: `{line}`"));
                };
                // Extract entry path after metadata columns (permissions, links, owner, group, size, date/time).
                // On BSD tar & GNU tar, the path follows after the time/year column.
                let entry_name = left
                    .split_whitespace()
                    .last()
                    .ok_or_else(|| format!("Symlink sin ruta en tar: `{line}`"))?;
                let rel = normalize_relative_entry_path(entry_name)?;
                validate_symlink_target_confined(&rel, target)?;
            }
            'h' | 'b' | 'c' | 'p' => {
                return Err(format!(
                    "Tipo de entrada tar no permitido (`{first}`): `{line}`"
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

fn verify_extracted_tree_confined(root: &Path) -> Result<(), String> {
    let canonical_root =
        fs::canonicalize(root).map_err(|e| format!("canonicalize extracted dir: {e}"))?;
    let mut stack = vec![canonical_root.clone()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("readdir {}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            visited += 1;
            if visited > MAX_ARCHIVE_ENTRIES {
                return Err("El paquete extraído excede el máximo de archivos permitidos.".into());
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| format!("lstat {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&path)
                    .map_err(|e| format!("readlink {}: {e}", path.display()))?;
                if target.is_absolute() {
                    return Err(format!(
                        "Symlink absoluto detectado tras extracción: {}",
                        path.display()
                    ));
                }
                let resolved = fs::canonicalize(&path).map_err(|_| {
                    format!(
                        "Symlink roto o fuera del paquete tras extracción: {}",
                        path.display()
                    )
                })?;
                if !resolved.starts_with(&canonical_root) {
                    return Err(format!(
                        "Symlink escapa de la carpeta de extracción: {} -> {}",
                        path.display(),
                        resolved.display()
                    ));
                }
            } else if meta.is_dir() {
                stack.push(path);
            }
        }
    }
    Ok(())
}

fn extract_zip_safe(archive_path: &Path, extracted_dir: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path)
        .map_err(|e| format!("No se pudo abrir .zip {}: {e}", archive_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Archivo .zip inválido: {e}"))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err("El archivo .zip contiene demasiadas entradas.".into());
    }
    let mut total_written: u64 = 0;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Error leyendo entrada .zip #{idx}: {e}"))?;
        let name = entry.name()
            .map_err(|e| format!("Nombre inválido en la entrada ZIP #{idx}: {e}"))?
            .into_owned();
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(format!(
                "Ruta zip-slip rechazada en .zip: `{}`",
                name
            ));
        };
        if let Some(mode) = entry.unix_mode() {
            let file_type = mode & 0o170000;
            if file_type == 0o120000 {
                return Err(format!(
                    "Symlink rechazado en archivo .zip: `{}`",
                    name
                ));
            }
        }
        let out_path = extracted_dir.join(&enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("mkdir {}: {e}", out_path.display()))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let mut outfile = fs::File::create(&out_path)
            .map_err(|e| format!("create {}: {e}", out_path.display()))?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| format!("read zip entry `{}`: {e}", name))?;
            if n == 0 {
                break;
            }
            total_written = total_written.saturating_add(n as u64);
            if total_written > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
                return Err("El archivo .zip excede el tamaño máximo permitido al descomprimir.".into());
            }
            outfile
                .write_all(&buf[..n])
                .map_err(|e| format!("write {}: {e}", out_path.display()))?;
        }
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let safe_mode = mode & 0o777;
            if safe_mode != 0 {
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(safe_mode));
            }
        }
    }
    verify_extracted_tree_confined(extracted_dir)?;
    Ok(())
}

fn extract_archive(archive_path: &Path, extracted_dir: &Path) -> Result<(), String> {
    let lower = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    fs::create_dir_all(extracted_dir).map_err(|e| format!("mkdir extracted: {e}"))?;

    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        validate_tar_archive_listing(archive_path)?;
        let mut cmd = Command::new("tar");
        cmd.arg("-xzf").arg(archive_path).arg("-C").arg(extracted_dir);
        let out = run_hidden(&mut cmd).map_err(|e| format!("tar -xzf falló: {e}"))?;
        if !out.status.success() {
            let _ = fs::remove_dir_all(extracted_dir);
            return Err(format!(
                "tar -xzf falló: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        if let Err(e) = verify_extracted_tree_confined(extracted_dir) {
            let _ = fs::remove_dir_all(extracted_dir);
            return Err(e);
        }
        return Ok(());
    }

    if lower.ends_with(".zip") {
        if let Err(e) = extract_zip_safe(archive_path, extracted_dir) {
            let _ = fs::remove_dir_all(extracted_dir);
            return Err(e);
        }
        return Ok(());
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
    let archive_file_name = if safe_asset.is_empty() {
        "cockpit-update.tar.gz".to_string()
    } else {
        safe_asset
    };
    let archive_path = version_dir.join(&archive_file_name);

    let expected_sha256 = fetch_release_expected_sha256(url, &archive_file_name);

    // Reutilizar actualización SOLO si existe un marcador de digest SHA-256 verificado que coincide
    // con el archivo en disco (y con el checksum remoto si fue publicado) y el payload sigue siendo válido.
    if extracted_dir.is_dir()
        && archive_path.is_file()
        && let Some(marker_digest) = read_verified_digest_marker(&version_dir)
        && let Ok(actual_digest) = sha256_file_hex(&archive_path)
        && constant_time_hex_eq(&actual_digest, &marker_digest)
        && expected_sha256
            .as_deref()
            .is_none_or(|exp| constant_time_hex_eq(&actual_digest, exp))
        && verify_extracted_tree_confined(&extracted_dir).is_ok()
        && let Ok((payload_path, is_mac_app)) = locate_staged_payload(&extracted_dir)
        && clear_macos_quarantine(&payload_path).is_ok()
    {
        return Ok(StagedRelease {
            version: update.latest_version.clone(),
            archive_path,
            extracted_dir,
            payload_path,
            is_mac_app,
        });
    }

    // Limpiar cualquier extracción previa no verificada o obsoleta antes de descargar/re-extraer.
    let _ = fs::remove_file(version_dir.join(VERIFIED_DIGEST_MARKER));
    if extracted_dir.exists() {
        let _ = fs::remove_dir_all(&extracted_dir);
    }

    fs::create_dir_all(&version_dir).map_err(|e| format!("mkdir updates: {e}"))?;
    let tmp_archive = version_dir.join(format!("download.{}.part", std::process::id()));
    let _ = fs::remove_file(&tmp_archive);

    let mut curl = Command::new("curl");
    curl.args([
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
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

    let verified_sha256 = verify_archive_sha256(&archive_path, expected_sha256.as_deref())?;

    if extracted_dir.exists() {
        let _ = fs::remove_dir_all(&extracted_dir);
    }
    extract_archive(&archive_path, &extracted_dir)?;
    let (payload_path, is_mac_app) = locate_staged_payload(&extracted_dir)?;
    if let Err(e) = clear_macos_quarantine(&payload_path) {
        let _ = fs::remove_dir_all(&extracted_dir);
        return Err(e);
    }
    write_verified_digest_marker(&version_dir, &verified_sha256)?;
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
    spawn_installer(staged, true)
}

/// Igual que `spawn_release_update_installer`, pero sin volver a abrir Cockpit: se usa al salir.
pub fn spawn_release_update_installer_on_exit(staged: &StagedRelease) -> Result<PathBuf, String> {
    spawn_installer(staged, false)
}

fn spawn_installer(staged: &StagedRelease, relaunch: bool) -> Result<PathBuf, String> {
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
    #[cfg(windows)]
    crate::bridges::sync_webview_loader(&current_exe, &helper_exe)
        .map_err(|e| format!("WebView2Loader.dll: {e}"))?;
    fs::copy(&current_exe, &helper_exe).map_err(|e| format!("copy updater helper: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&helper_exe, fs::Permissions::from_mode(0o755));
        let _ = clear_macos_quarantine(&helper_exe);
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
    if !relaunch {
        cmd.arg("--no-relaunch");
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
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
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

fn is_cockpit_process_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let base = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);
    matches!(
        base,
        "cockpit" | "cockpit.exe" | "orchestrator-ui" | "orchestrator-ui.exe"
    ) || base.starts_with("cockpit-")
        || base.starts_with("orchestrator-ui")
}

fn verify_pid_is_cockpit(sys: &System, target: Pid, pid: u32) -> bool {
    if let Some(p) = sys.process(target) {
        let name = p.name().to_string_lossy();
        if is_cockpit_process_name(&name) {
            return true;
        }
        if let Some(exe) = p.exe()
            && is_cockpit_process_name(&exe.to_string_lossy())
        {
            return true;
        }
    }
    #[cfg(unix)]
    {
        let mut ps = Command::new("ps");
        ps.args(["-p", &pid.to_string(), "-o", "comm="]);
        if let Ok(out) = run_hidden(&mut ps)
            && out.status.success()
        {
            let comm = String::from_utf8_lossy(&out.stdout);
            if is_cockpit_process_name(&comm) {
                return true;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
    false
}

fn wait_for_pid_exit(pid: u32, timeout: Duration, log_path: &Path) {
    if pid == 0 {
        return;
    }
    let target = Pid::from_u32(pid);
    let mut sys = System::new();
    let refresh_kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[target]), true, refresh_kind);
        if sys.process(target).is_none() {
            append_log(log_path, &format!("Parent PID {pid} exited cleanly."));
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[target]), true, refresh_kind);
    if !verify_pid_is_cockpit(&sys, target, pid) {
        append_log(
            log_path,
            &format!("Refusing to terminate PID {pid}: process does not match Cockpit/orchestrator-ui."),
        );
        return;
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
        let meta =
            fs::symlink_metadata(&s).map_err(|e| format!("lstat {}: {e}", s.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Symlink rechazado al copiar paquete de actualización: {}",
                s.display()
            ));
        }
        let d = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_recursive(&s, &d)?;
        } else if meta.is_file() {
            fs::copy(&s, &d).map_err(|e| format!("copy {} -> {}: {e}", s.display(), d.display()))?;
        }
    }
    Ok(())
}

fn path_has_control_chars(path: &Path) -> bool {
    path.to_string_lossy().chars().any(|c| c.is_control())
}

#[cfg(target_os = "macos")]
fn swap_mac_app_bundle(src_app: &Path, dst_app: &Path, log_path: &Path) -> Result<(), String> {
    let backup_app = dst_app.with_extension("app.bak");
    if path_has_control_chars(src_app)
        || path_has_control_chars(dst_app)
        || path_has_control_chars(&backup_app)
    {
        return Err("Ruta de actualización contiene caracteres de control no permitidos.".into());
    }
    verify_macos_codesign(src_app)?;
    prepare_mac_identity(src_app, dst_app, log_path, false)?;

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
            if let Err(e) = clear_macos_quarantine(dst_app) {
                if backup_app.exists() {
                    let failed = dst_app.with_extension("app.failed");
                    fs::rename(dst_app, &failed).map_err(|err| err.to_string())?;
                    fs::rename(&backup_app, dst_app).map_err(|err| err.to_string())?;
                }
                return Err(e);
            }
            let _ = fs::remove_dir_all(&backup_app);
            append_log(
                log_path,
                &format!("Replaced macOS app bundle -> {}", dst_app.display()),
            );
            Ok(())
        }
        Err(direct_err) => {
            append_log(
                log_path,
                &format!(
                    "Direct macOS bundle swap failed ({direct_err}); restoring backup / trying elevated swap..."
                ),
            );
            if backup_app.exists() && !dst_app.exists() {
                let _ = fs::rename(&backup_app, dst_app);
            }
            // Re-verify code signature before requesting administrator privileges.
            verify_macos_codesign(src_app)?;
            let apple_script = "on run argv\n\
                set srcPath to quoted form of item 1 of argv\n\
                set dstPath to quoted form of item 2 of argv\n\
                set bakPath to quoted form of item 3 of argv\n\
                do shell script \"rm -rf \" & bakPath & \" && mv \" & dstPath & \" \" & bakPath & \" && ditto \" & srcPath & \" \" & dstPath & \" && (xattr -dr com.apple.quarantine \" & dstPath & \" || true) && rm -rf \" & bakPath with administrator privileges\n\
                end run";
            let mut osa = Command::new("osascript");
            osa.args(["-e", apple_script, "--"])
                .arg(src_app)
                .arg(dst_app)
                .arg(&backup_app);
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

fn replace_binary_atomic(
    src: &Path,
    dst: &Path,
    backup_prefix: &str,
    log_path: &Path,
) -> Result<(), String> {
    let Some(parent) = dst.parent() else {
        return Err(format!("Destino sin carpeta padre: {}", dst.display()));
    };
    fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;

    let old_prefix = format!("{backup_prefix}.old.");
    let staging_prefix = format!("{backup_prefix}.staging.");
    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if fname.starts_with(&old_prefix) || fname.starts_with(&staging_prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let pid = std::process::id();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let staging = parent.join(format!("{backup_prefix}.staging.{pid}.{stamp}{ext}"));
    let backup = parent.join(format!("{backup_prefix}.old.{pid}.{stamp}{ext}"));

    fs::copy(src, &staging).map_err(|e| format!("copy staging {}: {e}", dst.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&staging, fs::Permissions::from_mode(0o755));
    }
    let had_old = dst.exists();
    if had_old && let Err(e) = fs::rename(dst, &backup) {
        let _ = fs::remove_file(&staging);
        return Err(format!("rename old {}: {e}", dst.display()));
    }
    if let Err(e) = fs::rename(&staging, dst) {
        let _ = fs::remove_file(&staging);
        if had_old && backup.exists() && !dst.exists() {
            let _ = fs::rename(&backup, dst);
        }
        return Err(format!("rename staging -> {}: {e}", dst.display()));
    }
    if had_old {
        let _ = fs::remove_file(&backup);
    }
    append_log(log_path, &format!("Replaced binary -> {}", dst.display()));
    Ok(())
}

fn swap_binary_dir(
    src_dir: &Path,
    dst_dir: &Path,
    exe_name: &str,
    log_path: &Path,
) -> Result<PathBuf, String> {
    #[cfg(windows)]
    let stable_mcp = Some(crate::bridges::stable_cockpit_mcp_target());
    #[cfg(not(windows))]
    let stable_mcp: Option<PathBuf> = None;
    #[cfg(windows)]
    let stable_shim = Some(crate::bridges::stable_cockpit_shim_target());
    #[cfg(not(windows))]
    let stable_shim: Option<PathBuf> = None;
    #[cfg(windows)]
    let shims_dir = Some(crate::cli_filter::cli_shims_dir());
    #[cfg(not(windows))]
    let shims_dir: Option<PathBuf> = None;

    swap_binary_dir_with_targets(
        src_dir,
        dst_dir,
        exe_name,
        stable_mcp.as_deref(),
        stable_shim.as_deref(),
        shims_dir.as_deref(),
        true,
        log_path,
    )
}

#[allow(clippy::too_many_arguments)]
fn swap_binary_dir_with_targets(
    src_dir: &Path,
    dst_dir: &Path,
    exe_name: &str,
    stable_mcp_target: Option<&Path>,
    stable_shim_target: Option<&Path>,
    shims_dir: Option<&Path>,
    verify_shim_exec: bool,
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
    #[cfg(windows)]
    crate::bridges::sync_webview_loader(&src_bin, &primary_dst)
        .map_err(|e| format!("WebView2Loader.dll: {e}"))?;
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
    }

    // Actualizar también el binario headless `cockpit-mcp` junto al binario principal en todos los OS.
    let mcp_name = if cfg!(windows) {
        "cockpit-mcp.exe"
    } else {
        "cockpit-mcp"
    };
    let src_mcp = src_dir.join(mcp_name);
    let dst_mcp = dst_dir.join(mcp_name);
    if src_mcp.is_file() {
        if let Err(e) = replace_binary_atomic(&src_mcp, &dst_mcp, "cockpit-mcp", log_path) {
            append_log(
                log_path,
                &format!("WARN: could not replace sibling `{mcp_name}`: {e}"),
            );
        }
    }

    // Actualizar el binario console-subsystem `cockpit-shim.exe` (Windows) y el lanzador ligero `cockpit-exec` cuando vengan en el paquete.
    let exec_name = if cfg!(windows) {
        "cockpit-exec.exe"
    } else {
        "cockpit-exec"
    };
    let src_exec = src_dir.join(exec_name);
    let dst_exec = dst_dir.join(exec_name);
    if src_exec.is_file() {
        if let Err(e) = replace_binary_atomic(&src_exec, &dst_exec, "cockpit-exec", log_path) {
            append_log(
                log_path,
                &format!("WARN: could not replace sibling `{exec_name}`: {e}"),
            );
        }
        #[cfg(windows)]
        if let Some(stable_mcp) = stable_mcp_target
            && let Some(bin_dir) = stable_mcp.parent()
        {
            let stable_exec = bin_dir.join("cockpit-exec.exe");
            let exec_src = if dst_exec.is_file() { &dst_exec } else { &src_exec };
            if let Err(e) = replace_binary_atomic(exec_src, &stable_exec, "cockpit-exec", log_path) {
                append_log(
                    log_path,
                    &format!("WARN: could not sync stable cockpit-exec: {e}"),
                );
            }
        }
    }

    let shim_name = if cfg!(windows) {
        "cockpit-shim.exe"
    } else {
        "cockpit-shim"
    };
    let src_shim = src_dir.join(shim_name);
    let dst_shim = dst_dir.join(shim_name);
    if src_shim.is_file() {
        if let Err(e) = replace_binary_atomic(&src_shim, &dst_shim, "cockpit-shim", log_path) {
            append_log(
                log_path,
                &format!("WARN: could not replace sibling `{shim_name}`: {e}"),
            );
        }
    }

    // Sincronizar `bin/cockpit-mcp.exe` estable desde el nuevo `cockpit-mcp.exe` (nunca pisarlo con GUI si existe).
    if let Some(stable_mcp) = stable_mcp_target {
        let mcp_source = if dst_mcp.is_file() {
            &dst_mcp
        } else if src_mcp.is_file() {
            &src_mcp
        } else {
            &primary_dst
        };
        #[cfg(windows)]
        let loader_ok = crate::bridges::sync_webview_loader(&primary_dst, stable_mcp).is_ok();
        #[cfg(not(windows))]
        let loader_ok = true;
        if loader_ok {
            if let Err(e) = replace_binary_atomic(mcp_source, stable_mcp, "cockpit-mcp", log_path) {
                append_log(
                    log_path,
                    &format!("WARN: could not sync stable cockpit-mcp: {e}"),
                );
            }
        }
    }

    // Sincronizar `bin/cockpit-shim.exe` y refrescar `cli_shims/` (o limpiar shims rotos si no se incluyó).
    let mut synced_shim_path: Option<PathBuf> = None;
    if let Some(stable_shim) = stable_shim_target {
        let shim_source = if dst_shim.is_file() {
            Some(dst_shim.as_path())
        } else if src_shim.is_file() {
            Some(src_shim.as_path())
        } else {
            None
        };
        if let Some(src_s) = shim_source {
            match replace_binary_atomic(src_s, stable_shim, "cockpit-shim", log_path) {
                Ok(()) => synced_shim_path = Some(stable_shim.to_path_buf()),
                Err(e) => {
                    append_log(
                        log_path,
                        &format!("WARN: could not sync stable cockpit-shim: {e}"),
                    );
                    synced_shim_path = Some(src_s.to_path_buf());
                }
            }
        }
    }
    #[cfg(any(target_os = "windows", test))]
    if let Some(sdir) = shims_dir {
        crate::cli_filter::refresh_windows_cli_shims_in(
            sdir,
            synced_shim_path.as_deref(),
            verify_shim_exec,
        );
    }
    #[cfg(not(any(target_os = "windows", test)))]
    let _ = (shims_dir, synced_shim_path, verify_shim_exec);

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

fn cleanup_applied_staged_version_dir(src: &Path, updates_root: &Path, log_path: &Path) {
    let Ok(root_canon) = fs::canonicalize(updates_root) else {
        return;
    };
    let Ok(src_canon) = fs::canonicalize(src) else {
        return;
    };
    let Ok(rel) = src_canon.strip_prefix(&root_canon) else {
        return;
    };
    let Some(Component::Normal(top_folder)) = rel.components().next() else {
        return;
    };
    let name = top_folder.to_string_lossy();
    if !name.starts_with('v') {
        return;
    }
    let ver_dir = root_canon.join(top_folder);
    if ver_dir.is_dir() && fs::remove_dir_all(&ver_dir).is_ok() {
        append_log(
            log_path,
            &format!("Cleaned applied staged update -> {}", ver_dir.display()),
        );
    }
}

fn validate_exe_name(exe_name: &str) -> Result<(), String> {
    if matches!(
        exe_name,
        "orchestrator-ui" | "orchestrator-ui.exe" | "Cockpit" | "Cockpit.exe"
    ) {
        Ok(())
    } else {
        Err(format!(
            "Nombre de ejecutable no permitido en --exe-name: `{exe_name}`"
        ))
    }
}

fn validate_update_source_in(src: &Path, updates_root: &Path) -> Result<PathBuf, String> {
    if path_has_control_chars(src) {
        return Err("Ruta --source contiene caracteres de control inválidos.".into());
    }
    let root_canon = fs::canonicalize(updates_root)
        .map_err(|e| format!("No se pudo resolver carpeta de updates: {e}"))?;
    let src_canon = fs::canonicalize(src)
        .map_err(|e| format!("No se pudo resolver --source `{}`: {e}", src.display()))?;
    if src_canon == root_canon || !src_canon.starts_with(&root_canon) {
        return Err(format!(
            "Ruta --source fuera del directorio de staging de updates: {}",
            src_canon.display()
        ));
    }
    Ok(src_canon)
}

fn is_protected_system_dir(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    if norm.is_empty() || norm.len() <= 2 {
        return true;
    }
    matches!(
        norm.as_str(),
        "/applications"
            | "/system"
            | "/library"
            | "/usr"
            | "/usr/bin"
            | "/usr/local"
            | "/usr/local/bin"
            | "/bin"
            | "/sbin"
            | "/etc"
            | "/var"
            | "/tmp"
            | "/private"
            | "/private/tmp"
            | "/users"
            | "/home"
            | "/opt"
            | "c:/windows"
            | "c:/windows/system32"
            | "c:/program files"
            | "c:/program files (x86)"
            | "c:/users"
    )
}

fn validate_update_target(dst: &Path, is_mac_app: bool, exe_name: &str) -> Result<PathBuf, String> {
    if path_has_control_chars(dst) {
        return Err("Ruta --target contiene caracteres de control inválidos.".into());
    }
    let resolved = if dst.exists() {
        fs::canonicalize(dst)
            .map_err(|e| format!("No se pudo resolver --target `{}`: {e}", dst.display()))?
    } else {
        let parent = dst
            .parent()
            .ok_or_else(|| "Ruta --target sin directorio padre.".to_string())?;
        let fname = dst
            .file_name()
            .ok_or_else(|| "Ruta --target sin nombre final.".to_string())?;
        fs::canonicalize(parent)
            .map_err(|e| format!("Directorio padre de --target inválido: {e}"))?
            .join(fname)
    };
    if is_protected_system_dir(&resolved) {
        return Err(format!(
            "Ruta --target protegida del sistema rechazada: {}",
            resolved.display()
        ));
    }
    if is_mac_app {
        let name = resolved.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name != "Cockpit.app" {
            return Err(format!(
                "Ruta --target de macOS debe ser un bundle `Cockpit.app`, recibido `{name}`."
            ));
        }
        return Ok(resolved);
    }

    if !resolved.is_dir() {
        return Err(format!(
            "Ruta --target debe ser un directorio existente: {}",
            resolved.display()
        ));
    }
    let dir_name = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let looks_like_cockpit_dir = dir_name.contains("cockpit")
        || dir_name.contains("orchestrator")
        || resolved.join(exe_name).is_file()
        || resolved.join("orchestrator-ui").is_file()
        || resolved.join("orchestrator-ui.exe").is_file()
        || resolved.join("Cockpit").is_file()
        || resolved.join("Cockpit.exe").is_file();
    if !looks_like_cockpit_dir {
        return Err(format!(
            "Ruta --target no parece una instalación válida de Cockpit: {}",
            resolved.display()
        ));
    }
    Ok(resolved)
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
    let mut relaunch = true;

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
            "--no-relaunch" => relaunch = false,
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

    let (Some(raw_src), Some(raw_dst)) = (source, target) else {
        append_log(&log_path, "ERROR: missing --source or --target.");
        return 2;
    };
    if let Err(e) = validate_exe_name(&exe_name) {
        append_log(&log_path, &format!("ERROR: {e}"));
        return 2;
    }
    let src = match validate_update_source_in(&raw_src, &updates_root_dir()) {
        Ok(p) => p,
        Err(e) => {
            append_log(&log_path, &format!("ERROR: {e}"));
            return 2;
        }
    };
    let dst = match validate_update_target(&raw_dst, is_mac_app, &exe_name) {
        Ok(p) => p,
        Err(e) => {
            append_log(&log_path, &format!("ERROR: {e}"));
            return 2;
        }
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
        cleanup_applied_staged_version_dir(&src, &updates_root_dir(), &log_path);
        if relaunch {
            append_log(&log_path, &format!("Launching {} via open -n...", dst.display()));
            let _ = Command::new("open")
                .arg("-n")
                .arg(&dst)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        append_log(&log_path, "=== Cockpit OTA Release Update completed ===");
        return 0;
    }

    let _ = is_mac_app;
    match swap_binary_dir(&src, &dst, &exe_name, &log_path) {
        Ok(launch_exe) => {
            cleanup_applied_staged_version_dir(&src, &updates_root_dir(), &log_path);
            if !relaunch {
                append_log(&log_path, "=== Cockpit OTA Release Update completed (on exit) ===");
                return 0;
            }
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

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn release_url_validation_pins_repo_and_rejects_userinfo_or_traversal() {
        assert!(is_allowed_release_url(
            "https://github.com/M4QSZ/agent-orchestrator/releases/download/v1.0.0/Cockpit.tar.gz"
        ));
        assert!(is_allowed_release_url(
            "https://objects.githubusercontent.com/github-production-release-asset/asset.zip"
        ));
        assert!(is_allowed_release_url(
            "https://release-assets.githubusercontent.com/release/asset.tar.gz"
        ));
        assert!(!is_allowed_release_url(
            "https://github.com/attacker/evil/releases/download/v1.0.0/Cockpit.tar.gz"
        ));
        assert!(!is_allowed_release_url(
            "https://user:pass@github.com/M4QSZ/agent-orchestrator/releases/download/v1.0.0/Cockpit.tar.gz"
        ));
        assert!(!is_allowed_release_url(
            "https://github.com/M4QSZ/agent-orchestrator/releases/download/../evil/Cockpit.tar.gz"
        ));
        assert!(!is_allowed_release_url(
            "http://github.com/M4QSZ/agent-orchestrator/releases/download/v1.0.0/Cockpit.tar.gz"
        ));
    }

    #[test]
    fn parses_sha256sums_and_verifies_archive_digest() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Cockpit-macos-arm64.tar.gz");
        fs::write(&file, b"cockpit-release-payload").unwrap();
        let actual = sha256_file_hex(&file).unwrap();
        let sums = format!(
            "0000000000000000000000000000000000000000000000000000000000000000  other.zip\n\
             {actual}  Cockpit-macos-arm64.tar.gz\n"
        );
        let parsed = parse_sha256_for_asset(&sums, "Cockpit-macos-arm64.tar.gz").unwrap();
        assert_eq!(parsed, actual);
        assert!(verify_archive_sha256(&file, Some(&parsed)).is_ok());

        let wrong = "f".repeat(64);
        assert!(verify_archive_sha256(&file, Some(&wrong)).is_err());
        assert!(!file.exists(), "corrupted archive must be removed on digest mismatch");
    }

    #[test]
    fn zip_extraction_blocks_zip_slip_paths() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("evil.zip");
        {
            let f = fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"pwned").unwrap();
            zw.finish().unwrap();
        }
        let extracted = dir.path().join("extracted");
        assert!(extract_archive(&zip_path, &extracted).is_err());
        assert!(!dir.path().join("escape.txt").exists());
    }

    #[test]
    fn validates_cli_update_arguments_strictly() {
        assert!(validate_exe_name("orchestrator-ui").is_ok());
        assert!(validate_exe_name("orchestrator-ui.exe").is_ok());
        assert!(validate_exe_name("Cockpit").is_ok());
        assert!(validate_exe_name("Cockpit.exe").is_ok());
        assert!(validate_exe_name("../sh").is_err());
        assert!(validate_exe_name("bin/sh").is_err());

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("updates");
        let inside = root.join("v1.0.0").join("extracted");
        let outside = dir.path().join("outside");
        fs::create_dir_all(&inside).unwrap();
        fs::create_dir_all(&outside).unwrap();
        assert!(validate_update_source_in(&inside, &root).is_ok());
        assert!(validate_update_source_in(&outside, &root).is_err());
        assert!(validate_update_source_in(&root, &root).is_err());

        let bad_target = dir.path().join("random_dir");
        fs::create_dir_all(&bad_target).unwrap();
        assert!(validate_update_target(&bad_target, false, "orchestrator-ui").is_err());
        let good_target = dir.path().join("Cockpit");
        fs::create_dir_all(&good_target).unwrap();
        assert!(validate_update_target(&good_target, false, "orchestrator-ui").is_ok());
        assert!(validate_update_target(&dir.path().join("Cockpit.app"), true, "Cockpit").is_ok());
        assert!(validate_update_target(&dir.path().join("Safari.app"), true, "Cockpit").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn copy_dir_recursive_rejects_symlinks() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        let dst = dir.path().join("dst");
        fs::create_dir_all(&src).unwrap();
        symlink("/etc/passwd", src.join("leak")).unwrap();
        assert!(copy_dir_recursive(&src, &dst).is_err());
    }

    // Opt in with a signed local fixture. All writes, including the negative
    // case, are confined to disposable copies of the bundle.
    #[cfg(target_os = "macos")]
    #[test]
    fn mac_identity_survives_ota_and_local_rebuild() {
        let Some(source) = std::env::var_os("COCKPIT_TEST_MAC_BUNDLE") else {
            return;
        };
        let source = PathBuf::from(source);
        let dir = tempfile::tempdir().unwrap();
        let installed = dir.path().join("Cockpit.app");
        let incoming = dir.path().join("Incoming.app");
        let log = dir.path().join("test.log");
        let original = mac_requirement(&source).unwrap().unwrap();
        let id = mac_plist_value(&source, "CFBundleIdentifier").unwrap();
        let other_id = if id == "com.m4qsz.cockpit" {
            "com.cockpit.desktop"
        } else {
            "com.m4qsz.cockpit"
        };
        let clone_app = |dest: &Path| {
            assert!(
                Command::new("/usr/bin/ditto")
                    .arg(&source)
                    .arg(dest)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        let change_id = |new_id: &str| {
            assert!(
                Command::new("/usr/bin/plutil")
                    .args(["-replace", "CFBundleIdentifier", "-string", new_id])
                    .arg(incoming.join("Contents/Info.plist"))
                    .status()
                    .unwrap()
                    .success()
            );
            assert!(
                Command::new("/usr/bin/codesign")
                    .args(["--force", "--deep", "--sign", "-"])
                    .arg(&incoming)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        let check = || {
            verify_macos_codesign(&installed).unwrap();
            assert_eq!(mac_plist_value(&installed, "CFBundleIdentifier").unwrap(), id);
            assert_eq!(mac_requirement(&installed).unwrap().unwrap(), original);
        };
        clone_app(&installed);
        clone_app(&incoming);
        change_id("invalid.fixture");
        assert!(swap_mac_app_bundle(&incoming, &installed, &log).is_err());
        check();
        change_id(other_id);
        swap_mac_app_bundle(&incoming, &installed, &log).unwrap();
        check();
        stage_mac_rebuild(&installed, Path::new("/usr/bin/true"), &log).unwrap();
        check();
        assert!(
            fs::metadata(mac_bundle_executable(&installed).unwrap())
                .unwrap()
                .len()
                < fs::metadata(mac_bundle_executable(&source).unwrap())
                    .unwrap()
                    .len()
        );
        println!("macOS identity verified for rejected update, OTA and rebuild: {id}");
    }

    #[test]
    fn parse_keychain_cert_sha1_extracts_valid_hash() {
        let sample = "\
SHA-256 hash: 234894110C0FDE40CA6631B8E9A40566F633DC7EF16BB51C4D71E5A4DE1B41A4
SHA-1 hash: 1C017B8200360E4A44443DF73CD6671360AE6C10
keychain: \"/Users/test/Library/Keychains/login.keychain-db\"
";
        assert_eq!(
            parse_keychain_cert_sha1(sample).as_deref(),
            Some("1C017B8200360E4A44443DF73CD6671360AE6C10")
        );
        assert_eq!(parse_keychain_cert_sha1("SHA-1 hash: not-a-hash"), None);
        assert_eq!(parse_keychain_cert_sha1(""), None);
    }

    #[test]
    fn swap_binary_dir_updates_sibling_and_stable_mcp_and_shim_without_gui_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("updates/v0.2.172/extracted");
        let dst = dir.path().join("install");
        let stable_mcp = dir.path().join("bin").join(if cfg!(windows) {
            "cockpit-mcp.exe"
        } else {
            "cockpit-mcp"
        });
        let stable_shim = dir.path().join("bin").join(if cfg!(windows) {
            "cockpit-shim.exe"
        } else {
            "cockpit-shim"
        });
        let shims_dir = dir.path().join("cli_shims");
        let log = dir.path().join("ota.log");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::create_dir_all(&shims_dir).unwrap();

        let ui_name = if cfg!(windows) {
            "orchestrator-ui.exe"
        } else {
            "orchestrator-ui"
        };
        let mcp_name = if cfg!(windows) {
            "cockpit-mcp.exe"
        } else {
            "cockpit-mcp"
        };
        let shim_name = if cfg!(windows) {
            "cockpit-shim.exe"
        } else {
            "cockpit-shim"
        };

        fs::write(dst.join(ui_name), b"old-ui").unwrap();
        fs::write(dst.join(mcp_name), b"old-mcp-dec22").unwrap();
        fs::write(dst.join(shim_name), b"old-shim").unwrap();
        fs::create_dir_all(stable_mcp.parent().unwrap()).unwrap();
        fs::write(&stable_mcp, b"stale-92mb-gui-copy").unwrap();
        fs::write(shims_dir.join("git.exe"), b"broken-old-mcp-shim").unwrap();

        fs::write(src.join(ui_name), b"new-ui-v172").unwrap();
        fs::write(src.join(mcp_name), b"new-mcp-v172").unwrap();
        fs::write(src.join(shim_name), b"new-cui-shim-v172").unwrap();

        let launched = swap_binary_dir_with_targets(
            &src,
            &dst,
            ui_name,
            Some(&stable_mcp),
            Some(&stable_shim),
            Some(&shims_dir),
            false,
            &log,
        )
        .unwrap();

        assert_eq!(launched, dst.join(ui_name));
        assert_eq!(fs::read(dst.join(ui_name)).unwrap(), b"new-ui-v172");
        assert_eq!(fs::read(dst.join(mcp_name)).unwrap(), b"new-mcp-v172");
        assert_eq!(fs::read(dst.join(shim_name)).unwrap(), b"new-cui-shim-v172");
        assert_eq!(
            fs::read(&stable_mcp).unwrap(),
            b"new-mcp-v172",
            "stable cockpit-mcp must come from cockpit-mcp, never GUI orchestrator-ui"
        );
        assert_eq!(fs::read(&stable_shim).unwrap(), b"new-cui-shim-v172");

        cleanup_applied_staged_version_dir(&src, &dir.path().join("updates"), &log);
        assert!(!dir.path().join("updates/v0.2.172").exists());
    }
}
