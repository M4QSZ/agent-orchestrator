//! Consulta de GitHub Releases con selección automática del binario para Windows, macOS o Linux.

use serde::Serialize;

use super::{CURRENT_VERSION, REPO_SLUG};

/// Información sobre la versión publicada más reciente en GitHub Releases.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub asset_url: Option<String>,
    /// URL del archivo comprimido óptimo para actualización automática in-app (`.tar.gz` en macOS/Linux, `.zip` en Windows).
    pub install_asset_url: Option<String>,
    pub install_asset_name: Option<String>,
    pub notes_preview: String,
}

/// Compara dos cadenas SemVer (`major.minor.patch`), tolerando prefijo `v` y sufijos.
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let clean = s.trim().trim_start_matches('v');
        let mut parts = clean.split('.').map(|p| {
            p.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        });
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(latest) > parse(current)
}

fn configured_repo_slug() -> String {
    std::env::var("COCKPIT_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.contains('/') && !s.contains(char::is_whitespace))
        .unwrap_or_else(|| REPO_SLUG.to_string())
}

pub(super) fn matches_os_and_arch(lower_name: &str, os: &str, arch: &str) -> bool {
    let mentions_arm = lower_name.contains("arm64") || lower_name.contains("aarch64");
    let mentions_x64 = lower_name.contains("x86_64")
        || lower_name.contains("amd64")
        || lower_name.contains("x64");
    let mentions_universal = lower_name.contains("universal");
    let arch_ok = if mentions_universal && os == "macos" {
        true
    } else if !mentions_arm && !mentions_x64 {
        true
    } else if arch == "aarch64" {
        mentions_arm
    } else if arch == "x86_64" {
        mentions_x64
    } else {
        true
    };
    if !arch_ok {
        return false;
    }
    match os {
        "windows" => {
            lower_name.ends_with(".exe")
                || lower_name.ends_with(".msi")
                || (lower_name.ends_with(".zip")
                    && !lower_name.contains("macos")
                    && !lower_name.contains("darwin")
                    && !lower_name.contains("linux"))
        }
        "macos" => {
            lower_name.ends_with(".dmg")
                || lower_name.ends_with(".pkg")
                || ((lower_name.contains("macos") || lower_name.contains("darwin"))
                    && (lower_name.ends_with(".tar.gz") || lower_name.ends_with(".zip")))
        }
        _ => {
            lower_name.ends_with(".appimage")
                || lower_name.ends_with(".deb")
                || (lower_name.contains("linux") && lower_name.ends_with(".tar.gz"))
        }
    }
}

pub(super) fn matches_current_os_asset(lower_name: &str) -> bool {
    matches_os_and_arch(lower_name, std::env::consts::OS, std::env::consts::ARCH)
}

/// Puntúa la idoneidad de un asset para auto-actualización in-app sin instalador externo.
/// Mayor puntuación = mejor; `None` = no compatible para OTA automática.
pub(super) fn ota_install_priority(lower_name: &str, os: &str, arch: &str) -> Option<u8> {
    if !matches_os_and_arch(lower_name, os, arch) {
        return None;
    }
    match os {
        "macos" => {
            if lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tgz") {
                Some(30)
            } else if lower_name.ends_with(".zip") {
                Some(20)
            } else {
                None
            }
        }
        "windows" => {
            if lower_name.ends_with(".zip") {
                Some(30)
            } else if lower_name.ends_with(".exe") {
                Some(10)
            } else {
                None
            }
        }
        _ => {
            if lower_name.ends_with(".tar.gz") || lower_name.ends_with(".tgz") {
                Some(30)
            } else {
                None
            }
        }
    }
}

pub(super) fn select_install_asset(
    assets: &[serde_json::Value],
    os: &str,
    arch: &str,
) -> Option<(String, String)> {
    assets
        .iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?;
            let lower = name.to_ascii_lowercase();
            let prio = ota_install_priority(&lower, os, arch)?;
            let url = item.get("browser_download_url")?.as_str()?.to_string();
            Some((prio, name.to_string(), url))
        })
        .max_by_key(|(prio, _, _)| *prio)
        .map(|(_, name, url)| (name, url))
}

/// Consulta `releases/latest` del repositorio configurado y selecciona el artefacto del SO actual.
pub fn check_github_release() -> Result<UpdateInfo, String> {
    let repo = configured_repo_slug();
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let raw = crate::http_client::get_text(
        &url,
        &[
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", "Cockpit-Updater/1.0"),
        ],
        10,
        512 * 1024,
        false,
        None,
    )
    .map_err(|e| format!("No se pudo conectar a GitHub Releases: {e}"))?;
    let val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Respuesta inválida de GitHub Releases: {e}"))?;
    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(CURRENT_VERSION);
    let fallback_url = format!("https://github.com/{repo}/releases");
    let release_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&fallback_url)
        .to_string();
    let notes_preview = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(2000)
        .collect::<String>();
    let assets_slice = val
        .get("assets")
        .and_then(|a| a.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let asset_url = assets_slice.iter().find_map(|item| {
        let name = item.get("name")?.as_str()?.to_ascii_lowercase();
        if matches_current_os_asset(&name) {
            item.get("browser_download_url")?
                .as_str()
                .map(str::to_string)
        } else {
            None
        }
    });
    let (install_asset_name, install_asset_url) =
        select_install_asset(assets_slice, std::env::consts::OS, std::env::consts::ARCH)
            .map(|(n, u)| (Some(n), Some(u)))
            .unwrap_or((None, None));
    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: tag.trim_start_matches('v').to_string(),
        update_available: is_newer_semver(CURRENT_VERSION, tag),
        release_url,
        asset_url,
        install_asset_url,
        install_asset_name,
        notes_preview,
    })
}
