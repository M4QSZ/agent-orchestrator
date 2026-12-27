use super::*;

/// Comprueba si Roblox Studio GUI está en ejecución para que StudioMCP tenga herramientas activas.
/// Resultado cacheado 8 s para evitar enumerar todos los procesos del SO en cada turno/subagente.
pub fn is_roblox_studio_running() -> bool {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static CACHE: OnceLock<Mutex<Option<(Instant, bool)>>> = OnceLock::new();
    static SYS: OnceLock<Mutex<sysinfo::System>> = OnceLock::new();
    const TTL: Duration = Duration::from_secs(8);
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cell.lock()
        && let Some((at, val)) = *guard
        && at.elapsed() < TTL
    {
        return val;
    }
    let running = if let Ok(mut sys) = SYS.get_or_init(|| Mutex::new(sysinfo::System::new())).lock()
    {
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        sys.processes().values().any(|proc_| {
            let name = proc_.name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("robloxstudiobeta") || name == "robloxstudio"
        })
    } else {
        false
    };
    if let Ok(mut guard) = cell.lock() {
        *guard = Some((Instant::now(), running));
    }
    running
}

/// Localiza el binario `StudioMCP` más reciente de Roblox Studio (Windows y macOS).
pub fn find_roblox_studio_mcp_exe() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mac_bin = PathBuf::from("/Applications/RobloxStudio.app/Contents/MacOS/StudioMCP");
        if mac_bin.is_file() {
            return Some(mac_bin);
        }
    }
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let versions_dir = PathBuf::from(local).join("Roblox").join("Versions");
    let rd = std::fs::read_dir(versions_dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in rd.flatten() {
        let exe = entry.path().join("StudioMCP.exe");
        if exe.is_file() {
            let mtime = std::fs::metadata(&exe)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime > *t) {
                best = Some((mtime, exe));
            }
        }
    }
    best.map(|(_, p)| p)
}
