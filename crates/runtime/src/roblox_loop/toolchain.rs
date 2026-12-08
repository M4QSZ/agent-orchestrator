//! Inspección del toolchain Roblox (Rokit, Rojo, Selene, StyLua, Lune) y ejecución headless.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use super::detect::{collect_luau_files, detect_rojo_projects};

/// Informe de herramientas instaladas, manifiestos y librerías detectadas en un proyecto Roblox.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobloxToolchainReport {
    pub installed_tools: Vec<String>,
    pub missing_recommended: Vec<String>,
    pub manifests: Vec<String>,
    pub stack_detected: Vec<String>,
    pub selene_output: Option<String>,
    pub stylua_output: Option<String>,
    pub recommendations: Vec<String>,
}

/// Ejecuta un script Luau en milisegundos vía `lune run <script>` sin abrir Roblox Studio.
pub fn run_lune_headless(root: &Path, script: &Path, extra_args: &[String]) -> Result<String, String> {
    if !script.is_file() {
        return Err(format!("Luau script not found: `{}`", script.display()));
    }
    let mut cmd = Command::new("lune");
    cmd.current_dir(root).arg("run").arg(script).args(extra_args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| {
        format!(
            "lune no está instalado ({e}). Instálalo con `rokit add lune-org/lune` o `cargo install lune` para correr tests Luau headless en ms."
        )
    })?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() {
            "Lune OK (no output)".into()
        } else {
            stdout
        })
    } else {
        Err(format!(
            "Lune exit {:?}:\n{}\n{}",
            out.status.code(),
            stdout,
            stderr
        ))
    }
}

fn probe_cli_version(bin: &str, arg: &str) -> bool {
    let mut cmd = Command::new(bin);
    cmd.arg(arg);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output().is_ok_and(|o| o.status.success())
}

/// Devuelve una ruta temporal de `selene.toml` con `std = "roblox"` y exclusiones de carpetas
/// generadas/respaldos cuando el proyecto no tiene su propio `selene.toml` con `std` configurado.
/// Evita que Selene parsee `.lua` como Lua 5.1 (fallando en operadores Luau como `+=`).
pub fn ensure_default_selene_config(root: &Path) -> Option<std::path::PathBuf> {
    let local_cfg = root.join("selene.toml");
    if let Ok(content) = std::fs::read_to_string(&local_cfg) {
        let has_std = content
            .lines()
            .map(str::trim)
            .any(|l| !l.starts_with('#') && l.starts_with("std") && l.contains('='));
        if has_std {
            return None;
        }
    }
    let tmp_cfg = std::env::temp_dir().join("cockpit-selene-roblox.toml");
    let body = "std = \"roblox\"\n\
exclude = [\n  \
  \"artifacts/**\",\n  \
  \"**/artifacts/**\",\n  \
  \"backups/**\",\n  \
  \"backup/**\",\n  \
  \"respaldo*/**\",\n  \
  \"**/respaldo*/**\",\n  \
  \"Packages/**\",\n  \
  \"DevPackages/**\",\n  \
  \"node_modules/**\",\n  \
  \"target/**\",\n  \
  \".cockpit/**\"\n\
]\n";
    if std::fs::write(&tmp_cfg, body).is_ok() {
        Some(tmp_cfg)
    } else {
        None
    }
}

/// Inspecciona el toolchain Roblox (Rokit, Rojo, Selene, StyLua, Pesde, Wally, Lune, Blink, Zap)
/// y librerías usadas (`ProfileStore`, `AnalyticsService`, `ParallelLuau`, `Jecs`, `Vide`/`React`).
pub fn inspect_roblox_toolchain(root: &Path, run_checks: bool) -> RobloxToolchainReport {
    let mut installed = Vec::new();
    let mut missing = Vec::new();
    for (bin, arg, recommended) in [
        ("rokit", "--version", true),
        ("rojo", "--version", true),
        ("selene", "--version", true),
        ("stylua", "--version", true),
        ("lune", "--version", true),
        ("pesde", "--version", false),
        ("wally", "--version", false),
        ("blink", "--version", false),
        ("zap", "--version", false),
    ] {
        if probe_cli_version(bin, arg) {
            installed.push(bin.to_string());
        } else if recommended {
            missing.push(bin.to_string());
        }
    }

    let mut manifests = detect_rojo_projects(root);
    for name in [
        "rokit.toml",
        "aftman.toml",
        "pesde.toml",
        "wally.toml",
        "selene.toml",
        "stylua.toml",
        ".stylua.toml",
    ] {
        if root.join(name).is_file() {
            manifests.push(name.to_string());
        }
    }

    let mut files = Vec::new();
    collect_luau_files(root, 0, &mut files);
    let mut stack: HashSet<&'static str> = HashSet::new();
    for f in files.iter().take(400) {
        if let Ok(src) = std::fs::read_to_string(f) {
            if src.contains("ProfileStore") || src.contains("ProfileService") {
                stack.insert("ProfileStore");
            }
            if src.contains("AnalyticsService") {
                stack.insert("AnalyticsService");
            }
            if src.contains("task.desynchronize") || src.contains("Actor") {
                stack.insert("ParallelLuau");
            }
            if src.contains("jecs") || src.contains("Jecs") {
                stack.insert("Jecs");
            }
            if src.contains("Vide") || src.contains("React") {
                stack.insert("ReactiveUI");
            }
            if src.contains("Blink") || src.contains("Zap") {
                stack.insert("BufferNetcode(Blink/Zap)");
            }
        }
    }
    let mut stack_detected: Vec<String> = stack.into_iter().map(str::to_string).collect();
    stack_detected.sort();

    let run_tool = |bin: &str, args: &[&str]| -> Option<String> {
        let mut cmd = Command::new(bin);
        cmd.args(args).current_dir(root);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output().ok().map(|o| {
            let out = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            let trimmed: String = out.lines().take(30).collect::<Vec<_>>().join("\n");
            format!("exit={} | {}", o.status.code().unwrap_or(-1), trimmed.trim())
        })
    };

    let selene_output = if run_checks && installed.iter().any(|t| t == "selene") {
        if let Some(cfg) = ensure_default_selene_config(root) {
            let cfg_s = cfg.to_string_lossy().into_owned();
            run_tool("selene", &["--config", &cfg_s, "--display-style=quiet", "."])
        } else {
            run_tool("selene", &["--display-style=quiet", "."])
        }
    } else {
        None
    };
    let stylua_output = if run_checks && installed.iter().any(|t| t == "stylua") {
        run_tool("stylua", &["--check", "."])
    } else {
        None
    };

    let mut recommendations = Vec::new();
    if !stack_detected.iter().any(|s| s == "ProfileStore") {
        recommendations
            .push("Adoptar ProfileStore para DataStores con session locking (0 dupes/data loss).".into());
    }
    if !stack_detected.iter().any(|s| s == "AnalyticsService") {
        recommendations.push("Agregar AnalyticsService para funnels de entrada, tienda y retención.".into());
    }
    if !missing.is_empty() {
        recommendations.push(format!("Instalar vía Rokit: {}.", missing.join(", ")));
    }

    RobloxToolchainReport {
        installed_tools: installed,
        missing_recommended: missing,
        manifests,
        stack_detected,
        selene_output,
        stylua_output,
        recommendations,
    }
}
