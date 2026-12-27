use super::*;

pub(crate) fn stable_cockpit_mcp_target() -> PathBuf {
    crate::skills::app_data_dir()
        .join("bin")
        .join(if cfg!(windows) { "cockpit-mcp.exe" } else { "cockpit-mcp" })
}

#[allow(dead_code)]
pub(crate) fn stable_cockpit_shim_target() -> PathBuf {
    crate::skills::app_data_dir()
        .join("bin")
        .join(if cfg!(windows) { "cockpit-shim.exe" } else { "cockpit-shim" })
}

#[allow(dead_code)]
pub(crate) fn stable_cockpit_exec_target() -> PathBuf {
    crate::skills::app_data_dir()
        .join("bin")
        .join(if cfg!(windows) { "cockpit-exec.exe" } else { "cockpit-exec" })
}

/// A Windows GNU build needs its WebView2 import next to each executable,
/// including the detached installer and the stable MCP host. MSVC is static.
#[cfg(any(windows, test))]
pub(crate) fn sync_webview_loader(source: &Path, target: &Path) -> std::io::Result<()> {
    const NAME: &str = "WebView2Loader.dll";
    let src = source.with_file_name(NAME);
    if !src.try_exists()? {
        return Ok(());
    }
    let dst = target.with_file_name(NAME);
    let contents = std::fs::read(&src)?;
    if std::fs::read(&dst).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    let parent = dst.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut tmp, &contents)?;
    tmp.persist(&dst)?;
    Ok(())
}

#[test]
fn loader_follows_helpers_and_updates_only_when_shipped() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("orchestrator-ui.exe");
    let target = root.path().join("tools with spaces/cockpit-mcp.exe");
    let dst = target.with_file_name("WebView2Loader.dll");
    sync_webview_loader(&source, &target).unwrap();
    assert!(!dst.exists());
    for data in [b"one", b"one", b"two"] {
        std::fs::write(root.path().join("WebView2Loader.dll"), data).unwrap();
        sync_webview_loader(&source, &target).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), data);
    }
}

/// Copia atómicamente el binario de Cockpit a una ruta estable fuera de `target/release/`.
#[allow(dead_code)]
pub(in crate::bridges) fn sync_stable_mcp_binary(source: &Path, target: &Path) -> PathBuf {
    sync_stable_binary(source, target, "cockpit-mcp", true)
}

#[allow(dead_code)]
pub(crate) fn sync_stable_binary(
    source: &Path,
    target: &Path,
    prefix: &str,
    with_webview_loader: bool,
) -> PathBuf {
    let Ok(src_meta) = std::fs::metadata(source) else {
        return source.to_path_buf();
    };
    #[cfg(windows)]
    if with_webview_loader && sync_webview_loader(source, target).is_err() {
        return source.to_path_buf();
    }
    #[cfg(not(windows))]
    let _ = with_webview_loader;
    if let Ok(dst_meta) = std::fs::metadata(target) {
        let same_len = dst_meta.len() == src_meta.len();
        let up_to_date = match (dst_meta.modified().ok(), src_meta.modified().ok()) {
            (Some(dm), Some(sm)) => dm >= sm,
            _ => false,
        };
        if same_len && up_to_date {
            return target.to_path_buf();
        }
    }
    let Some(parent) = target.parent() else {
        return source.to_path_buf();
    };
    if std::fs::create_dir_all(parent).is_err() {
        return source.to_path_buf();
    }
    let old_prefix = format!("{prefix}.old.");
    if let Ok(rd) = std::fs::read_dir(parent) {
        for entry in rd.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .starts_with(&old_prefix)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let pid = std::process::id();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let staging = parent.join(format!("{prefix}.staging.{pid}.{stamp}{ext}"));
    if std::fs::copy(source, &staging).is_err() {
        let _ = std::fs::remove_file(&staging);
        return if target.is_file() { target.to_path_buf() } else { source.to_path_buf() };
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755));
    }
    let backup = if target.is_file() {
        let b = parent.join(format!("{prefix}.old.{pid}.{stamp}{ext}"));
        std::fs::rename(target, &b).ok().map(|_| b)
    } else {
        None
    };
    if std::fs::rename(&staging, target).is_ok() {
        if let Some(b) = backup {
            let _ = std::fs::remove_file(b);
        }
        target.to_path_buf()
    } else {
        let _ = std::fs::remove_file(&staging);
        if let Some(b) = backup && !target.is_file() {
            let _ = std::fs::rename(&b, target);
        }
        if target.is_file() { target.to_path_buf() } else { source.to_path_buf() }
    }
}

/// Devuelve la ruta estable para lanzar `cockpit --mcp-bridge` incluso durante recompilaciones.
pub fn stable_cockpit_mcp_exe_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_string_lossy().to_ascii_lowercase();
    if stem.contains("cockpit-mcp") && exe.is_file() {
        return Some(exe);
    }
    if (stem.contains("orchestrator-ui") || stem == "cockpit") && exe.is_file() {
        let mcp_name = if cfg!(windows) {
            "cockpit-mcp.exe"
        } else {
            "cockpit-mcp"
        };
        let sibling_mcp = exe.with_file_name(mcp_name);
        #[cfg(windows)]
        {
            let target = stable_cockpit_mcp_target();
            if sibling_mcp.is_file() {
                return Some(sync_stable_mcp_binary(&sibling_mcp, &target));
            }
            // Never overwrite an already-lean `bin/cockpit-mcp.exe` with the 88 MB GUI binary.
            if target.is_file()
                && let (Ok(t_meta), Ok(gui_meta)) = (std::fs::metadata(&target), std::fs::metadata(&exe))
                && t_meta.len() > 0
                && t_meta.len() < gui_meta.len()
            {
                return Some(target);
            }
            return Some(sync_stable_mcp_binary(&exe, &target));
        }
        #[cfg(not(windows))]
        {
            let source = if sibling_mcp.is_file() { sibling_mcp } else { exe };
            // On macOS/Linux open executables can be atomically replaced without file locks,
            // and copying outside `Cockpit.app` on macOS breaks bundle signing / inherits quarantine.
            return Some(source);
        }
    }
    None
}

/// Devuelve la ruta del lanzador ligero `cockpit-exec` (~400 KB) para `--exec-hidden` / `mcp_gate`,
/// cayendo a `cockpit-mcp` solo si `cockpit-exec` aún no está instalado junto al ejecutable.
pub fn stable_cockpit_exec_exe_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exec_name = if cfg!(windows) {
        "cockpit-exec.exe"
    } else {
        "cockpit-exec"
    };
    let sibling = exe.with_file_name(exec_name);
    #[cfg(windows)]
    {
        let target = stable_cockpit_exec_target();
        if sibling.is_file() {
            return Some(sync_stable_binary(&sibling, &target, "cockpit-exec", false));
        }
        if target.is_file() {
            return Some(target);
        }
    }
    #[cfg(not(windows))]
    if sibling.is_file() {
        return Some(sibling);
    }
    stable_cockpit_mcp_exe_path()
}

/// Auto-repara fuera del hilo UI los binarios auxiliares en `%LOCALAPPDATA%\agent-orchestrator\bin\`
/// (`cockpit-mcp`, `cockpit-exec`, `cockpit-shim`) contra los binarios hermanos del ejecutable actual
/// para sanar cualquier copia antigua/sobreescrita por OTA (p. ej. `bin/cockpit-mcp.exe` de 88 MB).
pub fn self_heal_helper_binaries() {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) else {
            return;
        };
        let low = stem.to_ascii_lowercase();
        if !low.contains("orchestrator-ui") && low != "cockpit" {
            return;
        }
        let sibling_mcp = exe.with_file_name("cockpit-mcp.exe");
        if sibling_mcp.is_file() {
            let _ = sync_stable_mcp_binary(&sibling_mcp, &stable_cockpit_mcp_target());
        }
        let sibling_exec = exe.with_file_name("cockpit-exec.exe");
        if sibling_exec.is_file() {
            let _ = sync_stable_binary(
                &sibling_exec,
                &stable_cockpit_exec_target(),
                "cockpit-exec",
                false,
            );
        }
        let sibling_shim = exe.with_file_name("cockpit-shim.exe");
        if sibling_shim.is_file() {
            let stable_shim = sync_stable_binary(
                &sibling_shim,
                &stable_cockpit_shim_target(),
                "cockpit-shim",
                false,
            );
            crate::cli_filter::refresh_windows_cli_shims_in(
                &crate::cli_filter::cli_shims_dir(),
                Some(&stable_shim),
                true,
            );
        }
    }
}
