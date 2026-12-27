use super::*;

pub(super) fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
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

pub(super) fn swap_binary_dir(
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
pub(super) fn swap_binary_dir_with_targets(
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
