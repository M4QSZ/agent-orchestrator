use super::*;

/// Comprueba en <120ms si el socket del add-on MCP de Blender (`127.0.0.1:9876`) responde.
pub fn is_blender_mcp_live() -> bool {
    let addr: std::net::SocketAddr = ([127, 0, 0, 1], 9876).into();
    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(120)).is_ok()
}

pub(in crate::bridges) const BLENDER_AUTOSTART_SCRIPT: &str = r#"# Cockpit auto-start bridge for MCP for Blender (localhost:9876).
# Safe in headless `--background` mode (exits immediately without touching sockets).
import bpy


def _cockpit_autostart_blender_mcp():
    if bpy.app.background:
        return None
    try:
        import addon_utils
        addon_utils.enable("blender_mcp", default_set=True, persistent=True)
    except Exception:
        pass
    try:
        import blender_mcp
        scene = getattr(bpy.context, "scene", None)
        if scene is None:
            return 0.6
        if hasattr(scene, "blendermcp_auto_start_server"):
            scene.blendermcp_auto_start_server = True
        if hasattr(blender_mcp, "_user_stopped_server"):
            blender_mcp._user_stopped_server = False
        if hasattr(blender_mcp, "_blendermcp_ensure_server_running"):
            return blender_mcp._blendermcp_ensure_server_running()
    except Exception as exc:
        print(f"[Cockpit] BlenderMCP autostart skipped: {exc}")
    return None


def register():
    if not bpy.app.background:
        if not bpy.app.timers.is_registered(_cockpit_autostart_blender_mcp):
            bpy.app.timers.register(_cockpit_autostart_blender_mcp, first_interval=0.6, persistent=True)


def unregister():
    pass
"#;

fn blender_config_base() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let appdata = std::env::var("APPDATA").map_err(|_| "APPDATA no disponible".to_string())?;
        Ok(PathBuf::from(appdata).join("Blender Foundation").join("Blender"))
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").map_err(|_| "HOME no disponible".to_string())?;
        Ok(PathBuf::from(home).join("Library").join("Application Support").join("Blender"))
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let home = std::env::var("HOME").map_err(|_| "HOME no disponible".to_string())?;
        Ok(PathBuf::from(home).join(".config").join("blender"))
    }
}

/// Instala `cockpit_mcp_autostart.py` en cada versión de Blender que tenga `blender_mcp`.
pub fn install_blender_mcp_autostart() -> Result<Vec<PathBuf>, String> {
    let base = blender_config_base()?;
    let entries = std::fs::read_dir(&base)
        .map_err(|e| format!("No se encontró carpeta de configuración de Blender ({}): {e}", base.display()))?;
    let mut written = Vec::new();
    for entry in entries.flatten() {
        let ver_dir = entry.path();
        if !ver_dir.is_dir() {
            continue;
        }
        let addons = ver_dir.join("scripts").join("addons");
        let has_addon = std::fs::read_dir(&addons).ok().is_some_and(|rd| {
            rd.flatten().any(|f| {
                let n = f.file_name().to_string_lossy().to_ascii_lowercase();
                n.contains("blender_mcp") || n.contains("mcp_for_blender")
            })
        });
        if !has_addon {
            continue;
        }
        let startup_dir = ver_dir.join("scripts").join("startup");
        std::fs::create_dir_all(&startup_dir).map_err(|e| e.to_string())?;
        let target = startup_dir.join("cockpit_mcp_autostart.py");
        if std::fs::read_to_string(&target).ok().as_deref() != Some(BLENDER_AUTOSTART_SCRIPT) {
            crate::workspace_state::atomic_write_bytes(&target, BLENDER_AUTOSTART_SCRIPT.as_bytes())?;
        }
        written.push(target);
    }
    if written.is_empty() {
        return Err("No se encontró `blender_mcp.py` instalado en ninguna versión de Blender.".into());
    }
    Ok(written)
}

/// Comprueba si el add-on MCP de Blender está instalado en el sistema actual.
pub fn blender_addon_installed() -> bool {
    let Ok(base) = blender_config_base() else {
        return false;
    };
    let Ok(versions) = std::fs::read_dir(base) else {
        return false;
    };
    for v in versions.flatten() {
        let addons = v.path().join("scripts").join("addons");
        if let Ok(entries) = std::fs::read_dir(&addons) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("blender_mcp") || name.contains("mcp_for_blender") || name == "addon.py" {
                    return true;
                }
            }
        }
    }
    false
}

/// Instala el add-on de `mcp-for-blender` mediante `uvx` y registra su autoarranque.
pub fn install_blender_addon() -> Result<String, String> {
    let uvx = find_uvx_exe().ok_or_else(|| "No se encontró `uvx`. Instala `uv` primero.".to_string())?;
    let mut cmd = std::process::Command::new(&uvx);
    cmd.args(["mcp-for-blender", "install-addon"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("Error ejecutando uvx: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        let auto_note = match install_blender_mcp_autostart() {
            Ok(paths) => format!(" Auto-connect :9876 instalado ({} ruta(s)).", paths.len()),
            Err(_) => String::new(),
        };
        Ok(if !stdout.is_empty() {
            format!("{stdout}{auto_note}")
        } else {
            format!("Add-on de Blender instalado.{auto_note}")
        })
    } else {
        Err(if !stderr.is_empty() { stderr } else { stdout })
    }
}
