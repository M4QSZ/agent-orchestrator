//! Pruebas unitarias del comparador de versiones y selector de instaladores.

use super::*;

#[test]
fn compares_semver_cleanly() {
    assert!(is_newer_semver("0.1.0", "v0.2.0"));
    assert!(is_newer_semver("0.1.0", "0.1.1"));
    assert!(!is_newer_semver("0.2.0", "v0.2.0"));
    assert!(!is_newer_semver("1.0.0", "v0.9.9"));
}

#[test]
fn matches_release_assets_by_os_and_arch() {
    use super::releases::matches_os_and_arch;

    assert!(matches_os_and_arch("cockpit-macos-arm64.tar.gz", "macos", "aarch64"));
    assert!(!matches_os_and_arch("cockpit-macos-x86_64.tar.gz", "macos", "aarch64"));
    assert!(matches_os_and_arch("cockpit-darwin-universal.tar.gz", "macos", "aarch64"));
    assert!(matches_os_and_arch("cockpit-linux-x86_64.tar.gz", "linux", "x86_64"));
    assert!(!matches_os_and_arch("cockpit-linux-x86_64.tar.gz", "linux", "aarch64"));
    assert!(matches_os_and_arch("cockpit-windows-x86_64.zip", "windows", "x86_64"));
    assert!(!matches_os_and_arch("cockpit-macos-arm64.zip", "windows", "x86_64"));
}

#[test]
fn selects_optimal_ota_archive_for_each_os() {
    use super::releases::select_install_asset;

    let assets = vec![
        serde_json::json!({
            "name": "Cockpit-macos-arm64.dmg",
            "browser_download_url": "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.3/Cockpit-macos-arm64.dmg"
        }),
        serde_json::json!({
            "name": "Cockpit-macos-arm64.tar.gz",
            "browser_download_url": "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.3/Cockpit-macos-arm64.tar.gz"
        }),
        serde_json::json!({
            "name": "Cockpit-windows-x86_64.zip",
            "browser_download_url": "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.3/Cockpit-windows-x86_64.zip"
        }),
        serde_json::json!({
            "name": "Cockpit-linux-x86_64.tar.gz",
            "browser_download_url": "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.3/Cockpit-linux-x86_64.tar.gz"
        }),
    ];

    let (mac_name, _) = select_install_asset(&assets, "macos", "aarch64").unwrap();
    assert_eq!(mac_name, "Cockpit-macos-arm64.tar.gz");
    let (win_name, _) = select_install_asset(&assets, "windows", "x86_64").unwrap();
    assert_eq!(win_name, "Cockpit-windows-x86_64.zip");
    let (lin_name, _) = select_install_asset(&assets, "linux", "x86_64").unwrap();
    assert_eq!(lin_name, "Cockpit-linux-x86_64.tar.gz");
}

#[test]
fn validates_release_url_and_dev_build_paths() {
    use super::ota::{is_allowed_release_url, is_dev_cargo_exe};
    use std::path::Path;

    assert!(is_allowed_release_url(
        "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.3/Cockpit-macos-arm64.tar.gz"
    ));
    assert!(is_allowed_release_url(
        "https://objects.githubusercontent.com/github-production-release-asset-123/file.zip"
    ));
    assert!(!is_allowed_release_url("http://github.com/M4QSZ/agent-orchestrator/file.zip"));
    assert!(!is_allowed_release_url("https://evil.example.com/file.zip"));

    assert!(!is_dev_cargo_exe(Path::new("/Applications/Cockpit.app/Contents/MacOS/Cockpit")));
    assert!(!is_dev_cargo_exe(Path::new(r"C:\Program Files\Cockpit\orchestrator-ui.exe")));
}
