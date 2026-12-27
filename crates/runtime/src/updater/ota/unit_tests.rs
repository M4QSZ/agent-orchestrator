use std::io::Write as _;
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
            hidden_command("/usr/bin/ditto")
                .arg(&source)
                .arg(dest)
                .status()
                .unwrap()
                .success()
        );
    };
    let change_id = |new_id: &str| {
        assert!(
            hidden_command("/usr/bin/plutil")
                .args(["-replace", "CFBundleIdentifier", "-string", new_id])
                .arg(incoming.join("Contents/Info.plist"))
                .status()
                .unwrap()
                .success()
        );
        assert!(
            hidden_command("/usr/bin/codesign")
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
