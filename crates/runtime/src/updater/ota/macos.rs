use super::*;

pub(super) fn verify_macos_codesign(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = hidden_command("codesign");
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
pub(super) fn parse_keychain_cert_sha1(output: &str) -> Option<String> {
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
pub(super) fn mac_requirement(app: &Path) -> Result<Option<String>, String> {
    let mut cmd = hidden_command("/usr/bin/codesign");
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
pub(super) fn mac_plist_value(app: &Path, key: &str) -> Result<String, String> {
    let mut cmd = hidden_command("/usr/bin/plutil");
    cmd.args(["-extract", key, "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"));
    let out = run_hidden(&mut cmd)?;
    if !out.status.success() {
        return Err(format!("Info.plist inválido ({key})"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(target_os = "macos")]
pub(in crate::updater) fn mac_bundle_executable(bundle: &Path) -> Result<PathBuf, String> {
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
    let mut find = hidden_command("/usr/bin/security");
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
        let mut change = hidden_command("/usr/bin/plutil");
        change
            .args(["-replace", "CFBundleIdentifier", "-string", &target_id])
            .arg(candidate.join("Contents/Info.plist"));
        if !run_hidden(&mut change)?.status.success() {
            return Err("No se pudo conservar el identificador de la app.".into());
        }
    }
    let mut sign = hidden_command("/usr/bin/codesign");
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
pub(in crate::updater) fn stage_mac_rebuild(installed: &Path, exe: &Path, log: &Path) -> Result<(), String> {
    let dir = tempfile::Builder::new()
        .prefix("cockpit-stage-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    let candidate = dir.path().join("Cockpit.app");
    let mut copy = hidden_command("/usr/bin/ditto");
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

pub(super) fn clear_macos_quarantine(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        verify_macos_codesign(path)?;
        let mut cmd = hidden_command("xattr");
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
pub(super) fn find_mac_app_bundle(dir: &Path, depth: usize) -> Option<PathBuf> {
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

#[cfg(target_os = "macos")]
pub(super) fn swap_mac_app_bundle(src_app: &Path, dst_app: &Path, log_path: &Path) -> Result<(), String> {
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
            let mut ditto = hidden_command("ditto");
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
            let mut osa = hidden_command("osascript");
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
