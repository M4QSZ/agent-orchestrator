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

const FALLBACK_REPO_SLUG: &str = "M4QSZ/agent-orchestrator";

pub(super) fn is_valid_repo_slug(slug: &str) -> bool {
    let Some((owner, repo)) = slug.split_once('/') else {
        return false;
    };
    if repo.contains('/') {
        return false;
    }
    let valid_part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    };
    valid_part(owner) && valid_part(repo)
}

pub(super) fn configured_repo_slug() -> String {
    if let Ok(raw) = std::env::var("COCKPIT_UPDATE_REPO") {
        let trimmed = raw.trim();
        if is_valid_repo_slug(trimmed) {
            return trimmed.to_string();
        }
    }
    if is_valid_repo_slug(REPO_SLUG) {
        REPO_SLUG.to_string()
    } else {
        FALLBACK_REPO_SLUG.to_string()
    }
}

pub(super) fn matches_os_and_arch(lower_name: &str, os: &str, arch: &str) -> bool {
    // A ZIP without a desktop platform can be an iOS simulator. Never
    // offer mobile packages or their checksums to a desktop installer.
    if lower_name.split(['-', '_', '.']).any(|part| {
        matches!(part, "ios" | "iphoneos" | "iphonesimulator" | "android" | "simulator")
    }) {
        return false;
    }
    let mentions_arm = lower_name.contains("arm64") || lower_name.contains("aarch64");
    let mentions_x64 = lower_name.contains("x86_64")
        || lower_name.contains("amd64")
        || lower_name.contains("x64");
    let mentions_universal = lower_name.contains("universal");
    let arch_ok = if (mentions_universal && os == "macos") || (!mentions_arm && !mentions_x64) {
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
                    && lower_name.split(['-', '_', '.']).any(|part| {
                        matches!(part, "win" | "windows" | "win64" | "win32")
                    })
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
        "linux" => {
            lower_name.ends_with(".appimage")
                || lower_name.ends_with(".deb")
                || (lower_name.contains("linux") && lower_name.ends_with(".tar.gz"))
        }
        _ => false,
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
        .filter(|tag| {
            let version = tag.strip_prefix('v').unwrap_or(tag);
            version.split('.').count() == 3 && version.split('.').all(|p| {
                !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u64>().is_ok()
            })
        })
        .ok_or("GitHub no devolvió una versión estable válida.")?;
    let raw_body = val.get("body").and_then(|v| v.as_str());
    super::whats_new::record_publication(
        tag,
        val.get("published_at").and_then(|v| v.as_str()),
        raw_body,
    );
    let fallback_url = format!("https://github.com/{repo}/releases");
    let release_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&fallback_url)
        .to_string();
    let notes_preview = raw_body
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

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn validates_github_repo_slug_strictly() {
        assert!(is_valid_repo_slug("M4QSZ/agent-orchestrator"));
        assert!(is_valid_repo_slug("org_1/repo.name-2"));
        assert!(!is_valid_repo_slug(""));
        assert!(!is_valid_repo_slug("onlyowner"));
        assert!(!is_valid_repo_slug("owner/repo/extra"));
        assert!(!is_valid_repo_slug("../evil"));
        assert!(!is_valid_repo_slug("owner/.."));
        assert!(!is_valid_repo_slug("owner/repo?foo=bar"));
        assert!(!is_valid_repo_slug("owner/repo#frag"));
        assert!(!is_valid_repo_slug("owner/repo@evil"));
        assert!(!is_valid_repo_slug("owner/repo with space"));
    }

    #[test]
    fn mixed_release_never_offers_mobile_packages_on_desktop() {
        let assets: Vec<_> = [
            "Cockpit-android-debug.apk",
            "Cockpit-ios-simulator.zip",
            "Cockpit-iOS.ipa",
            "Cockpit-linux-x86_64.tar.gz",
            "Cockpit-macos-arm64.dmg",
            "Cockpit-macos-arm64.tar.gz",
            "Cockpit-windows-x86_64.zip",
            "Cockpit-windows-x86_64.zip.sha256",
        ].into_iter().map(|name| serde_json::json!({
            "name": name, "browser_download_url": format!("https://example.org/{name}")
        })).collect();
        for (os, arch, file) in [
            ("windows", "x86_64", "Cockpit-windows-x86_64.zip"),
            ("linux", "x86_64", "Cockpit-linux-x86_64.tar.gz"),
            ("macos", "aarch64", "Cockpit-macos-arm64.tar.gz"),
        ] {
            assert_eq!(select_install_asset(&assets, os, arch).unwrap().0, file);
        }
        assert!(!matches_os_and_arch("cockpit-ios-simulator.zip", "windows", "x86_64"));
        assert!(select_install_asset(&assets[..3], "windows", "x86_64").is_none());
        assert!(select_install_asset(&assets, "windows", "aarch64").is_none());
        assert!(select_install_asset(&assets, "macos", "x86_64").is_none());
    }
}
