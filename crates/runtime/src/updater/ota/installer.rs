use super::*;

fn find_enclosing_mac_app(exe: &Path) -> Option<PathBuf> {
    for anc in exe.ancestors() {
        if anc
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".app"))
            && anc.join("Contents").join("MacOS").is_dir()
        {
            return Some(anc.to_path_buf());
        }
    }
    None
}

/// Lanza el proceso helper desacoplado (`--apply-release-update`) para reemplazar la app en disco
/// justo después de que la instancia actual cierre y relanzar automáticamente la versión nueva.
pub fn spawn_release_update_installer(staged: &StagedRelease) -> Result<PathBuf, String> {
    spawn_installer(staged, true)
}

/// Igual que `spawn_release_update_installer`, pero sin volver a abrir Cockpit: se usa al salir.
pub fn spawn_release_update_installer_on_exit(staged: &StagedRelease) -> Result<PathBuf, String> {
    spawn_installer(staged, false)
}

fn spawn_installer(staged: &StagedRelease, relaunch: bool) -> Result<PathBuf, String> {
    if !staged.payload_path.exists() {
        return Err("El paquete preparado ya no existe; vuelve a descargar.".into());
    }
    let current_exe =
        std::env::current_exe().map_err(|e| format!("No se pudo resolver current_exe: {e}"))?;
    let current_pid = std::process::id();

    let (target_path, exe_name, is_mac_app) = if cfg!(target_os = "macos")
        && staged.is_mac_app
        && let Some(app_bundle) = find_enclosing_mac_app(&current_exe)
    {
        (app_bundle, "Cockpit".to_string(), true)
    } else {
        let dir = current_exe
            .parent()
            .ok_or_else(|| "Ejecutable sin carpeta padre.".to_string())?
            .to_path_buf();
        let name = current_exe
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "orchestrator-ui.exe".into()
                } else {
                    "orchestrator-ui".into()
                }
            });
        (dir, name, false)
    };

    // Copiar el helper fuera del directorio que vamos a reemplazar (evita locks en Windows y
    // permite mover/reemplazar `Cockpit.app` en macOS sin borrar su propio binario en ejecución).
    let helper_dir = updates_root_dir();
    fs::create_dir_all(&helper_dir).map_err(|e| format!("mkdir helper dir: {e}"))?;
    let helper_ext = if cfg!(windows) { ".exe" } else { "" };
    let helper_exe = helper_dir.join(format!("cockpit-updater.{current_pid}{helper_ext}"));
    #[cfg(windows)]
    crate::bridges::sync_webview_loader(&current_exe, &helper_exe)
        .map_err(|e| format!("WebView2Loader.dll: {e}"))?;
    fs::copy(&current_exe, &helper_exe).map_err(|e| format!("copy updater helper: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&helper_exe, fs::Permissions::from_mode(0o755));
        let _ = clear_macos_quarantine(&helper_exe);
    }

    let mut cmd = Command::new(&helper_exe);
    cmd.arg("--apply-release-update")
        .arg("--source")
        .arg(&staged.payload_path)
        .arg("--target")
        .arg(&target_path)
        .arg("--exe-name")
        .arg(&exe_name)
        .arg("--pid")
        .arg(current_pid.to_string())
        .arg("--version")
        .arg(&staged.version);
    if is_mac_app {
        cmd.arg("--mac-app");
    }
    if !relaunch {
        cmd.arg("--no-relaunch");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        if cmd.spawn().is_err() {
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
            cmd.spawn()
                .map_err(|e| format!("Falló lanzar actualizador: {e}"))?;
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        cmd.spawn()
            .map_err(|e| format!("Falló lanzar actualizador: {e}"))?;
    }

    Ok(crate::skills::app_data_dir().join("release-update.log"))
}

fn is_cockpit_process_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let base = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);
    matches!(
        base,
        "cockpit" | "cockpit.exe" | "orchestrator-ui" | "orchestrator-ui.exe"
    ) || base.starts_with("cockpit-")
        || base.starts_with("orchestrator-ui")
}

fn verify_pid_is_cockpit(sys: &System, target: Pid, pid: u32) -> bool {
    if let Some(p) = sys.process(target) {
        let name = p.name().to_string_lossy();
        if is_cockpit_process_name(&name) {
            return true;
        }
        if let Some(exe) = p.exe()
            && is_cockpit_process_name(&exe.to_string_lossy())
        {
            return true;
        }
    }
    #[cfg(unix)]
    {
        let mut ps = Command::new("ps");
        ps.args(["-p", &pid.to_string(), "-o", "comm="]);
        if let Ok(out) = run_hidden(&mut ps)
            && out.status.success()
        {
            let comm = String::from_utf8_lossy(&out.stdout);
            if is_cockpit_process_name(&comm) {
                return true;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
    false
}

pub(super) fn wait_for_pid_exit(pid: u32, timeout: Duration, log_path: &Path) {
    if pid == 0 {
        return;
    }
    let target = Pid::from_u32(pid);
    let mut sys = System::new();
    let refresh_kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[target]), true, refresh_kind);
        if sys.process(target).is_none() {
            append_log(log_path, &format!("Parent PID {pid} exited cleanly."));
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[target]), true, refresh_kind);
    if !verify_pid_is_cockpit(&sys, target, pid) {
        append_log(
            log_path,
            &format!("Refusing to terminate PID {pid}: process does not match Cockpit/orchestrator-ui."),
        );
        return;
    }
    append_log(
        log_path,
        &format!("Parent PID {pid} still alive after {}s; forcing close.", timeout.as_secs()),
    );
    if let Some(p) = sys.process(target) {
        let _ = p.kill();
        std::thread::sleep(Duration::from_millis(600));
    }
}
