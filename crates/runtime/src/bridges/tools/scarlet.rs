use super::*;

/// URL oficial de descargas de Scarlet (editor de video open-source con MCP nativo).
pub const SCARLET_RELEASES_URL: &str = "https://github.com/Forward-Future/scarlet/releases/latest";

/// Localiza el binario sidecar oficial `scarlet-engine` (Windows/macOS/Linux) para `scarlet-engine mcp`.
pub fn find_scarlet_mcp_exe() -> Option<PathBuf> {
    let bin_names: &[&str] = if cfg!(windows) {
        &[
            "scarlet-engine.exe",
            "scarlet-engine-x86_64-pc-windows-msvc.exe",
            "scarlet-engine.cmd",
        ]
    } else {
        &["scarlet-engine"]
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in bin_names {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(&local);
            for dir in [
                base.join("Scarlet"),
                base.join("Scarlet").join("binaries"),
                base.join("Programs").join("Scarlet"),
                base.join("Programs").join("Scarlet").join("binaries"),
            ] {
                for name in bin_names {
                    candidates.push(dir.join(name));
                }
            }
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                let dir = PathBuf::from(pf).join("Scarlet");
                for name in bin_names {
                    candidates.push(dir.join(name));
                    candidates.push(dir.join("binaries").join(name));
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Scarlet.app/Contents/MacOS/scarlet-engine"));
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(
                PathBuf::from(&home)
                    .join("Applications")
                    .join("Scarlet.app")
                    .join("Contents")
                    .join("MacOS")
                    .join("scarlet-engine"),
            );
            candidates.push(PathBuf::from(&home).join(".local").join("bin").join("scarlet-engine"));
        }
        candidates.push(PathBuf::from("/opt/homebrew/bin/scarlet-engine"));
        candidates.push(PathBuf::from("/usr/local/bin/scarlet-engine"));
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(&home).join(".local").join("bin").join("scarlet-engine"));
        }
        for p in [
            "/usr/bin/scarlet-engine",
            "/usr/local/bin/scarlet-engine",
            "/opt/Scarlet/scarlet-engine",
            "/usr/lib/scarlet/scarlet-engine",
        ] {
            candidates.push(PathBuf::from(p));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Localiza el ejecutable principal de la app de escritorio Scarlet (para abrirla desde Cockpit).
pub fn find_scarlet_app_exe() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates = Vec::new();
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(&local);
            candidates.push(base.join("Scarlet").join("Scarlet.exe"));
            candidates.push(base.join("Programs").join("Scarlet").join("Scarlet.exe"));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(var) {
                candidates.push(PathBuf::from(pf).join("Scarlet").join("Scarlet.exe"));
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(target_os = "macos")]
    {
        let mut candidates = vec![PathBuf::from("/Applications/Scarlet.app")];
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(home).join("Applications").join("Scarlet.app"));
        }
        candidates.into_iter().find(|p| p.exists())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                let p = dir.join("scarlet");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        for p in ["/usr/bin/scarlet", "/usr/local/bin/scarlet", "/opt/Scarlet/scarlet"] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
        None
    }
}

/// Comprueba si la app de escritorio Scarlet (o su motor `scarlet-engine`) está en ejecución.
pub fn is_scarlet_running() -> bool {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    sys.processes().values().any(|proc_| {
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        name == "scarlet"
            || name == "scarlet.exe"
            || name.starts_with("scarlet-engine")
    })
}

/// Abre Scarlet Desktop si está instalado, o abre la página oficial de descargas si falta.
pub fn launch_scarlet_app() -> Result<String, String> {
    if is_scarlet_running() {
        return Ok("✓ Scarlet ya está abierto y listo para recibir comandos MCP (`scarlet-engine mcp`).".into());
    }
    if let Some(app) = find_scarlet_app_exe() {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&app)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("No se pudo abrir Scarlet ({}): {e}", app.display()))?;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let mut cmd = std::process::Command::new(&app);
            cmd.stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            cmd.spawn()
                .map_err(|e| format!("No se pudo abrir Scarlet ({}): {e}", app.display()))?;
        }
        return Ok(format!(
            "✓ Scarlet abierto ({}). El puente MCP conectará automáticamente al proyecto activo.",
            app.display()
        ));
    }
    crate::browser_open::open_url(SCARLET_RELEASES_URL)
        .map_err(|e| format!("No se encontró Scarlet instalado y falló abrir descargas: {e}"))?;
    Ok(format!(
        "Scarlet no está instalado todavía. Se abrió {SCARLET_RELEASES_URL} para descargarlo."
    ))
}
