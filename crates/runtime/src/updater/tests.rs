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
