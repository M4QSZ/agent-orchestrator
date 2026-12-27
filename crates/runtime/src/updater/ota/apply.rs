use super::*;

pub(super) fn cleanup_applied_staged_version_dir(src: &Path, updates_root: &Path, log_path: &Path) {
    let Ok(root_canon) = fs::canonicalize(updates_root) else {
        return;
    };
    let Ok(src_canon) = fs::canonicalize(src) else {
        return;
    };
    let Ok(rel) = src_canon.strip_prefix(&root_canon) else {
        return;
    };
    let Some(Component::Normal(top_folder)) = rel.components().next() else {
        return;
    };
    let name = top_folder.to_string_lossy();
    if !name.starts_with('v') {
        return;
    }
    let ver_dir = root_canon.join(top_folder);
    if ver_dir.is_dir() && fs::remove_dir_all(&ver_dir).is_ok() {
        append_log(
            log_path,
            &format!("Cleaned applied staged update -> {}", ver_dir.display()),
        );
    }
}

pub(super) fn validate_exe_name(exe_name: &str) -> Result<(), String> {
    if matches!(
        exe_name,
        "orchestrator-ui" | "orchestrator-ui.exe" | "Cockpit" | "Cockpit.exe"
    ) {
        Ok(())
    } else {
        Err(format!(
            "Nombre de ejecutable no permitido en --exe-name: `{exe_name}`"
        ))
    }
}

pub(super) fn validate_update_source_in(src: &Path, updates_root: &Path) -> Result<PathBuf, String> {
    if path_has_control_chars(src) {
        return Err("Ruta --source contiene caracteres de control inválidos.".into());
    }
    let root_canon = fs::canonicalize(updates_root)
        .map_err(|e| format!("No se pudo resolver carpeta de updates: {e}"))?;
    let src_canon = fs::canonicalize(src)
        .map_err(|e| format!("No se pudo resolver --source `{}`: {e}", src.display()))?;
    if src_canon == root_canon || !src_canon.starts_with(&root_canon) {
        return Err(format!(
            "Ruta --source fuera del directorio de staging de updates: {}",
            src_canon.display()
        ));
    }
    Ok(src_canon)
}

fn is_protected_system_dir(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    if norm.is_empty() || norm.len() <= 2 {
        return true;
    }
    matches!(
        norm.as_str(),
        "/applications"
            | "/system"
            | "/library"
            | "/usr"
            | "/usr/bin"
            | "/usr/local"
            | "/usr/local/bin"
            | "/bin"
            | "/sbin"
            | "/etc"
            | "/var"
            | "/tmp"
            | "/private"
            | "/private/tmp"
            | "/users"
            | "/home"
            | "/opt"
            | "c:/windows"
            | "c:/windows/system32"
            | "c:/program files"
            | "c:/program files (x86)"
            | "c:/users"
    )
}

pub(super) fn validate_update_target(dst: &Path, is_mac_app: bool, exe_name: &str) -> Result<PathBuf, String> {
    if path_has_control_chars(dst) {
        return Err("Ruta --target contiene caracteres de control inválidos.".into());
    }
    let resolved = if dst.exists() {
        fs::canonicalize(dst)
            .map_err(|e| format!("No se pudo resolver --target `{}`: {e}", dst.display()))?
    } else {
        let parent = dst
            .parent()
            .ok_or_else(|| "Ruta --target sin directorio padre.".to_string())?;
        let fname = dst
            .file_name()
            .ok_or_else(|| "Ruta --target sin nombre final.".to_string())?;
        fs::canonicalize(parent)
            .map_err(|e| format!("Directorio padre de --target inválido: {e}"))?
            .join(fname)
    };
    if is_protected_system_dir(&resolved) {
        return Err(format!(
            "Ruta --target protegida del sistema rechazada: {}",
            resolved.display()
        ));
    }
    if is_mac_app {
        let name = resolved.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name != "Cockpit.app" {
            return Err(format!(
                "Ruta --target de macOS debe ser un bundle `Cockpit.app`, recibido `{name}`."
            ));
        }
        return Ok(resolved);
    }

    if !resolved.is_dir() {
        return Err(format!(
            "Ruta --target debe ser un directorio existente: {}",
            resolved.display()
        ));
    }
    let dir_name = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let looks_like_cockpit_dir = dir_name.contains("cockpit")
        || dir_name.contains("orchestrator")
        || resolved.join(exe_name).is_file()
        || resolved.join("orchestrator-ui").is_file()
        || resolved.join("orchestrator-ui.exe").is_file()
        || resolved.join("Cockpit").is_file()
        || resolved.join("Cockpit.exe").is_file();
    if !looks_like_cockpit_dir {
        return Err(format!(
            "Ruta --target no parece una instalación válida de Cockpit: {}",
            resolved.display()
        ));
    }
    Ok(resolved)
}

/// Punto de entrada CLI para `--apply-release-update` (ejecutado por el helper desacoplado).
pub fn run_apply_release_update_cli(args: &[String]) -> i32 {
    let mut source: Option<PathBuf> = None;
    let mut target: Option<PathBuf> = None;
    let mut exe_name = if cfg!(windows) {
        "orchestrator-ui.exe".to_string()
    } else {
        "orchestrator-ui".to_string()
    };
    let mut parent_pid: u32 = 0;
    let mut version = String::new();
    let mut is_mac_app = false;
    let mut relaunch = true;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--source" => {
                i += 1;
                source = args.get(i).map(PathBuf::from);
            }
            "--target" => {
                i += 1;
                target = args.get(i).map(PathBuf::from);
            }
            "--exe-name" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    exe_name = v.clone();
                }
            }
            "--pid" => {
                i += 1;
                parent_pid = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            "--version" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    version = v.clone();
                }
            }
            "--mac-app" => is_mac_app = true,
            "--no-relaunch" => relaunch = false,
            _ => {}
        }
        i += 1;
    }

    let log_path = crate::skills::app_data_dir().join("release-update.log");
    let now = chrono::Local::now().to_rfc3339();
    let _ = fs::write(
        &log_path,
        format!("=== Cockpit OTA Release Update v{version} started {now} ===\n"),
    );

    let (Some(raw_src), Some(raw_dst)) = (source, target) else {
        append_log(&log_path, "ERROR: missing --source or --target.");
        return 2;
    };
    if let Err(e) = validate_exe_name(&exe_name) {
        append_log(&log_path, &format!("ERROR: {e}"));
        return 2;
    }
    let src = match validate_update_source_in(&raw_src, &updates_root_dir()) {
        Ok(p) => p,
        Err(e) => {
            append_log(&log_path, &format!("ERROR: {e}"));
            return 2;
        }
    };
    let dst = match validate_update_target(&raw_dst, is_mac_app, &exe_name) {
        Ok(p) => p,
        Err(e) => {
            append_log(&log_path, &format!("ERROR: {e}"));
            return 2;
        }
    };
    append_log(
        &log_path,
        &format!(
            "source={} target={} pid={} mac_app={}",
            src.display(),
            dst.display(),
            parent_pid,
            is_mac_app
        ),
    );

    wait_for_pid_exit(parent_pid, Duration::from_secs(20), &log_path);
    std::thread::sleep(Duration::from_millis(400));

    #[cfg(target_os = "macos")]
    if is_mac_app {
        if let Err(e) = swap_mac_app_bundle(&src, &dst, &log_path) {
            append_log(&log_path, &format!("ERROR: {e}"));
            return 1;
        }
        cleanup_applied_staged_version_dir(&src, &updates_root_dir(), &log_path);
        if relaunch {
            append_log(&log_path, &format!("Launching {} via open -n...", dst.display()));
            let _ = Command::new("open")
                .arg("-n")
                .arg(&dst)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        append_log(&log_path, "=== Cockpit OTA Release Update completed ===");
        return 0;
    }

    let _ = is_mac_app;
    match swap_binary_dir(&src, &dst, &exe_name, &log_path) {
        Ok(launch_exe) => {
            cleanup_applied_staged_version_dir(&src, &updates_root_dir(), &log_path);
            if !relaunch {
                append_log(&log_path, "=== Cockpit OTA Release Update completed (on exit) ===");
                return 0;
            }
            append_log(&log_path, &format!("Launching updated Cockpit: {}", launch_exe.display()));
            let mut launch = Command::new(&launch_exe);
            launch
                .current_dir(&dst)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                launch.creation_flags(0x0000_0200);
            }
            if let Err(e) = launch.spawn() {
                append_log(&log_path, &format!("Failed launching updated binary: {e}"));
            }
            append_log(&log_path, "=== Cockpit OTA Release Update completed ===");
            0
        }
        Err(e) => {
            append_log(&log_path, &format!("ERROR: {e}"));
            1
        }
    }
}
