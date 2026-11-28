//! Detección de proyectos Unity, inspección del toolchain y generación de playbook contextual.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use super::UnityToolchainReport;

#[cfg(windows)]
pub(super) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Verifica si `root` corresponde a un proyecto Unity válido (`ProjectSettings/ProjectVersion.txt` y `Assets/`).
pub fn is_unity_project(root: &Path) -> bool {
    root.join("ProjectSettings")
        .join("ProjectVersion.txt")
        .is_file()
        && root.join("Assets").is_dir()
}

/// Lee la versión del Editor declarada en `ProjectSettings/ProjectVersion.txt`.
pub fn read_unity_version(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join("ProjectSettings").join("ProjectVersion.txt")).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("m_EditorVersion:") {
            let v = rest.trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Busca el ejecutable de Unity Editor instalado vía Unity Hub para `version` (o la versión más reciente).
pub fn find_unity_editor_exe(version: Option<&str>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let hub_root = PathBuf::from(r"C:\Program Files\Unity\Hub\Editor");
        if let Some(v) = version {
            let exact = hub_root.join(v).join("Editor").join("Unity.exe");
            if exact.is_file() {
                return Some(exact);
            }
        }
        if let Ok(entries) = fs::read_dir(&hub_root) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("Editor").join("Unity.exe"))
                .filter(|p| p.is_file())
                .collect();
            candidates.sort();
            if let Some(last) = candidates.pop() {
                return Some(last);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let hub_root = PathBuf::from("/Applications/Unity/Hub/Editor");
        if let Some(v) = version {
            let exact = hub_root
                .join(v)
                .join("Unity.app")
                .join("Contents")
                .join("MacOS")
                .join("Unity");
            if exact.is_file() {
                return Some(exact);
            }
        }
        if let Ok(entries) = fs::read_dir(&hub_root) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| {
                    e.path()
                        .join("Unity.app")
                        .join("Contents")
                        .join("MacOS")
                        .join("Unity")
                })
                .filter(|p| p.is_file())
                .collect();
            candidates.sort();
            if let Some(last) = candidates.pop() {
                return Some(last);
            }
        }
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let hub_root = PathBuf::from(home).join("Unity").join("Hub").join("Editor");
            if let Some(v) = version {
                let exact = hub_root.join(v).join("Editor").join("Unity");
                if exact.is_file() {
                    return Some(exact);
                }
            }
            if let Ok(entries) = fs::read_dir(&hub_root) {
                let mut candidates: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path().join("Editor").join("Unity"))
                    .filter(|p| p.is_file())
                    .collect();
                candidates.sort();
                if let Some(last) = candidates.pop() {
                    return Some(last);
                }
            }
        }
    }
    None
}

/// Extrae las claves de `dependencies` en `Packages/manifest.json`.
pub(super) fn read_manifest_packages(root: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(root.join("Packages").join("manifest.json")) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    val.get("dependencies")
        .and_then(|d| d.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// Determina el Render Pipeline activo a partir de los paquetes de `manifest.json`.
pub(super) fn detect_render_pipeline(packages: &[String]) -> String {
    if packages
        .iter()
        .any(|p| p.contains("render-pipelines.high-definition"))
    {
        "HDRP".to_string()
    } else if packages
        .iter()
        .any(|p| p.contains("render-pipelines.universal"))
    {
        "URP".to_string()
    } else {
        "Built-in".to_string()
    }
}

/// Comprueba de forma silenciosa si un comando externo responde con éxito.
fn has_command(cmd: &str, arg: &str) -> bool {
    let mut c = Command::new(cmd);
    c.arg(arg);
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    c.output().map(|o| o.status.success()).unwrap_or(false)
}

/// Recorre recursivamente `Assets/` recopilando scripts `.cs`, archivos `.asmdef` y escenas `.unity`.
pub(super) fn walk_assets(
    dir: &Path,
    out_cs: &mut Vec<PathBuf>,
    asmdefs: &mut usize,
    scenes: &mut Vec<PathBuf>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk_assets(&path, out_cs, asmdefs, scenes);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            match ext.to_ascii_lowercase().as_str() {
                "cs" => out_cs.push(path),
                "asmdef" => *asmdefs += 1,
                "unity" => scenes.push(path),
                _ => {}
            }
        }
    }
}

/// Inspecciona el proyecto Unity y devuelve un reporte completo de paquetes, herramientas y métricas.
pub fn inspect_unity_toolchain(root: &Path) -> UnityToolchainReport {
    let is_proj = is_unity_project(root);
    let version = read_unity_version(root);
    let editor_exe =
        find_unity_editor_exe(version.as_deref()).map(|p| p.to_string_lossy().into_owned());
    let packages = read_manifest_packages(root);
    let render_pipeline = detect_render_pipeline(&packages);
    let has_input_system = packages.iter().any(|p| p == "com.unity.inputsystem");
    let has_test_framework = packages.iter().any(|p| p == "com.unity.test-framework");
    let has_unity_mcp_package = packages
        .iter()
        .any(|p| p.to_ascii_lowercase().contains("mcp"));
    let has_unitask = packages
        .iter()
        .any(|p| p.to_ascii_lowercase().contains("unitask"));
    let has_animancer = packages
        .iter()
        .any(|p| p.to_ascii_lowercase().contains("animancer"))
        || root.join("Assets").join("Plugins").join("Animancer").is_dir();
    let has_vcontainer = packages
        .iter()
        .any(|p| p.to_ascii_lowercase().contains("vcontainer"));
    let has_r3 = packages
        .iter()
        .any(|p| p == "com.cysharp.r3" || p.to_ascii_lowercase().contains(".r3"));
    let has_animation_rigging = packages.iter().any(|p| p == "com.unity.animation.rigging");
    let has_netcode = packages.iter().any(|p| {
        let l = p.to_ascii_lowercase();
        l.contains("netcode") || l.contains("fishnet") || l.contains("fusion")
    });

    let mut cs_files = Vec::new();
    let mut asmdefs = 0usize;
    let mut scenes = Vec::new();
    let assets_dir = root.join("Assets");
    if assets_dir.is_dir() {
        walk_assets(&assets_dir, &mut cs_files, &mut asmdefs, &mut scenes);
    }

    UnityToolchainReport {
        is_unity_project: is_proj,
        unity_version: version,
        unity_editor_exe: editor_exe,
        render_pipeline,
        packages,
        has_input_system,
        has_test_framework,
        has_unity_mcp_package,
        has_unitask,
        has_animancer,
        has_vcontainer,
        has_r3,
        has_animation_rigging,
        has_netcode,
        has_dotnet: has_command("dotnet", "--version"),
        has_uvx: crate::bridges::find_uvx_exe().is_some(),
        cs_file_count: cs_files.len(),
        asmdef_count: asmdefs,
        scene_count: scenes.len(),
    }
}

/// Genera una pista compacta de contexto Unity para inyectar automáticamente en prompts cuando
/// el directorio de trabajo es un proyecto Unity.
pub fn unity_project_context_hint(root: &Path) -> Option<String> {
    if !is_unity_project(root) {
        return None;
    }
    let ver = read_unity_version(root).unwrap_or_else(|| "unknown".into());
    let pkgs = read_manifest_packages(root);
    let rp = detect_render_pipeline(&pkgs);
    let input = if pkgs.iter().any(|p| p == "com.unity.inputsystem") {
        "InputSystem"
    } else {
        "LegacyInput"
    };
    Some(format!(
        "[Unity Playbook: Unity {ver} | {rp} | {input}. Use `cockpit_unity_audit(action:'audit'|'toolchain'|'test')` ($0) + MCP `unity-mcp` when connected. Avoid GC allocs/GetComponent/Find/Camera.main in Update/FixedUpdate, always unsubscribe `-=` in OnDisable/OnDestroy, keep scenes/asmdefs clean. Recommended AI-friendly Unity 6 stack when scaling: UniTask (zero-alloc async), Animancer (C# code-driven animation vs YAML Animator), VContainer (DI), R3 (reactive), Animation Rigging (IK), NGO/FishNet (only if multiplayer).]"
    ))
}
