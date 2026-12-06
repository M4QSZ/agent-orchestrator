//! Ejecución headless multiplataforma de Blender, arranque de Blender MCP y descarga PBR CC0.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::snippet::{SCRIPT_REL_PATH, resolve_script_path};
use super::types::BlenderAuditOptions;

/// Ejecuta `asset_polish_roblox.py` de forma headless sobre un `.blend` o malla importada sin abrir ventanas.
pub fn run_headless(repo_root: &Path, opts: &BlenderAuditOptions) -> Result<String, String> {
    let blend_arg = opts.blend_file.as_deref().filter(|s| !s.trim().is_empty());
    let mut import_arg = opts.import_mesh.as_deref().filter(|s| !s.trim().is_empty());

    let resolved_blend = match blend_arg {
        Some(p) => {
            let low = p.to_ascii_lowercase();
            if low.ends_with(".glb")
                || low.ends_with(".gltf")
                || low.ends_with(".obj")
                || low.ends_with(".fbx")
                || low.ends_with(".stl")
            {
                if import_arg.is_none() {
                    import_arg = Some(p);
                }
                None
            } else {
                if !Path::new(p).is_file() {
                    return Err(format!("Archivo .blend no encontrado: `{p}`"));
                }
                Some(p)
            }
        }
        None => None,
    };

    if let Some(imp) = import_arg {
        if !Path::new(imp).is_file() {
            return Err(format!("Archivo mesh no encontrado: `{imp}`"));
        }
    } else if resolved_blend.is_none() {
        return Err("Missing `blend_file` or `import_mesh` for headless Blender run; omit `run_headless` to get the inline MCP snippet.".into());
    }

    let script_path = resolve_script_path(repo_root)
        .ok_or_else(|| format!("Script `{SCRIPT_REL_PATH}` no encontrado."))?;

    let blender_bin = find_blender_exe().unwrap_or_else(|| "blender".to_string());
    let mut cmd = Command::new(&blender_bin);
    cmd.arg("--background");
    if let Some(bf) = resolved_blend {
        cmd.arg(bf);
    }
    cmd.arg("--python")
        .arg(&script_path)
        .arg("--")
        .args(["--mode", &opts.mode, "--max-tris", &opts.max_tris.to_string()]);
    if let Some(imp) = import_arg {
        cmd.args(["--import-mesh", imp]);
    }
    if let Some(ref exp) = opts.export_path {
        cmd.args(["--export", exp]);
    }
    if let Some(ref rdir) = opts.render_dir {
        cmd.args(["--render-dir", rdir]);
    }
    if opts.retopo_quads {
        cmd.arg("--retopo-quads");
    }
    if let Some(tf) = opts.target_faces {
        cmd.args(["--target-faces", &tf.to_string()]);
    }
    if let Some(ref sep) = opts.separate_parts {
        cmd.args(["--separate-parts", sep]);
    }
    if let Some(ref mat) = opts.material_preset {
        cmd.args(["--material-preset", mat]);
    }
    if let Some(ref bake) = opts.bake_pbr_dir {
        cmd.args(["--bake-pbr-dir", bake, "--bake-res", &opts.bake_res.to_string()]);
    } else if opts.mode.eq_ignore_ascii_case("blender_to_roblox_pbr") {
        cmd.args(["--bake-res", &opts.bake_res.clamp(256, 1024).to_string()]);
    }
    if let Some(ts) = opts.target_studs.filter(|v| v.is_finite() && *v > 0.0) {
        cmd.args(["--target-studs", &ts.to_string()]);
    }
    if opts.studs_to_meters {
        cmd.arg("--studs-to-meters");
    }
    if opts.rig_r15 {
        cmd.arg("--rig-r15");
    }
    if let Some(ref sa) = opts.source_anim_path {
        cmd.args(["--source-anim", sa]);
    }
    if let Some(ref cs) = opts.contact_sheet_path {
        cmd.args(["--contact-sheet", cs]);
    }
    if let Some(ref on) = opts.object_name {
        cmd.args(["--object-name", on]);
    }
    if let Some(ref jt) = opts.joint_type {
        cmd.args(["--joint-type", jt]);
    }
    if let Some(ref ja) = opts.joint_axis {
        cmd.args(["--joint-axis", ja]);
    }
    if let Some(ref he) = opts.hinge_edge {
        cmd.args(["--hinge-edge", he]);
    }
    if let Some(mn) = opts.min_limit {
        cmd.args(["--min-limit", &mn.to_string()]);
    }
    if let Some(mx) = opts.max_limit {
        cmd.args(["--max-limit", &mx.to_string()]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("No se pudo ejecutar `{blender_bin}`: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if let Some(json_line) = stdout
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with("COCKPIT_BLENDER_JSON:"))
    {
        return Ok(json_line
            .trim_start()
            .trim_start_matches("COCKPIT_BLENDER_JSON:")
            .trim()
            .to_string());
    }
    if out.status.success() {
        Ok(stdout.trim().chars().take(3000).collect())
    } else {
        Err(format!(
            "Blender devolvió error ({:?}): {}",
            out.status.code(),
            stderr.trim().chars().take(1200).collect::<String>()
        ))
    }
}

/// Garantiza que Blender GUI esté abierto y escuchando en `localhost:9876` para Blender MCP.
pub fn ensure_blender_mcp_running(blend_file: Option<&str>, wait_secs: u64) -> Result<String, String> {
    if crate::bridges::is_blender_mcp_live() {
        return Ok("OK: Blender MCP ya está conectado y respondiendo en localhost:9876.".into());
    }
    let auto_paths = crate::bridges::install_blender_mcp_autostart()?;
    let blender = find_blender_exe().ok_or_else(|| {
        "No se encontró Blender instalado en este equipo (Windows/macOS/Linux).".to_string()
    })?;
    let mut cmd = Command::new(&blender);
    if let Some(bf) = blend_file.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.arg(bf);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()
        .map_err(|e| format!("Error lanzando Blender `{blender}`: {e}"))?;

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait_secs.clamp(4, 30));
    while std::time::Instant::now() < deadline {
        if crate::bridges::is_blender_mcp_live() {
            return Ok(format!(
                "OK: Blender lanzado y MCP activo en localhost:9876 (autostart en {}).",
                auto_paths
                    .first()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err("Blender se abrió pero localhost:9876 aún no respondió en el tiempo límite; revisa Panel N > MCP for Blender o espera 3s y reintenta.".into())
}

/// Busca o descarga mapas PBR CC0 de Poly Haven en `<project_root>/.cockpit/pbr_cache/` (Rust puro, 0 Python).
pub fn run_pbr_fetch(
    _repo_root: &Path,
    project_root: &Path,
    asset_id: Option<&str>,
    search_query: Option<&str>,
    resolution: &str,
) -> Result<String, String> {
    super::pbr::run_pbr_fetch_native(project_root, asset_id, search_query, resolution)
}

/// Localiza el binario de Blender en Windows, macOS o Linux.
fn find_blender_exe() -> Option<String> {
    #[cfg(windows)]
    {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let base = PathBuf::from(pf).join("Blender Foundation");
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("blender.exe"))
                .filter(|p| p.is_file())
                .collect();
            candidates.sort();
            if let Some(latest) = candidates.pop() {
                return Some(latest.to_string_lossy().into_owned());
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let mac_bin = PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender");
        if mac_bin.is_file() {
            return Some(mac_bin.to_string_lossy().into_owned());
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let local_bin = PathBuf::from(home).join(".local").join("bin").join("blender");
            if local_bin.is_file() {
                return Some(local_bin.to_string_lossy().into_owned());
            }
        }
        for path in ["/usr/bin/blender", "/usr/local/bin/blender", "/snap/bin/blender"] {
            if Path::new(path).is_file() {
                return Some(path.to_string());
            }
        }
    }
    None
}
