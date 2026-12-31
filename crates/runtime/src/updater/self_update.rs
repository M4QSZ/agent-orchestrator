//! Auto-actualizador nativo en Rust (`orchestrator-ui --apply-update` / `cockpit-mcp --apply-update`).
// cockpit-size: Native self-update CLI orchestrates build locks, process replacement, rollback, and relaunch atomically.
//!
//! Sustituye por completo `scripts/apply-self-update.ps1`: elimina PowerShell en runtime,
//! bloqueos de ExecutionPolicy/antivirus y flashes de consola, y unifica Windows, macOS y Linux.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};

/// Opciones del subcomando `--apply-update`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfUpdateOpts {
    pub repo_root: PathBuf,
    pub launch_after_build: bool,
    pub skip_tests: bool,
    pub sync_global_mcp: bool,
}

/// Parsea argumentos tras `--apply-update`.
pub fn parse_self_update_args(args: &[String]) -> Result<SelfUpdateOpts, String> {
    let mut repo_root: Option<PathBuf> = None;
    let mut launch_after_build = true;
    let mut skip_tests = false;
    let mut sync_global_mcp = true;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--repo-root" | "-RepoRoot" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err("Falta ruta tras `--repo-root`.".into());
                };
                repo_root = Some(PathBuf::from(val));
            }
            "--skip-tests" | "-SkipTests" => skip_tests = true,
            "--no-launch" => launch_after_build = false,
            "--no-sync-mcp" => sync_global_mcp = false,
            "--sync-mcp" => sync_global_mcp = true,
            _ => {}
        }
        i += 1;
    }

    let resolved_root = repo_root
        .or_else(crate::bridges::detect_cockpit_repo_root)
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| "No se pudo determinar la raíz del repositorio `agent-orchestrator`.".to_string())?;

    Ok(SelfUpdateOpts {
        repo_root: resolved_root,
        launch_after_build,
        skip_tests,
        sync_global_mcp,
    })
}

/// Lanza `--apply-update` en un proceso independiente (desacoplado) para que sobreviva
/// al cierre de Cockpit o del servidor MCP. Multiplataforma (Windows, macOS y Linux).
pub fn spawn_detached_self_update(repo_root: &Path, skip_tests: bool) -> Result<PathBuf, String> {
    spawn_detached_self_update_with_launch(repo_root, skip_tests, true)
}

/// Igual que `spawn_detached_self_update`, permitiendo omitir el reinicio (`launch_after_build = false` -> `--no-launch`)
/// para compilar y actualizar binarios en sitio sin interrumpir sesiones abiertas.
pub fn spawn_detached_self_update_with_launch(
    repo_root: &Path,
    skip_tests: bool,
    launch_after_build: bool,
) -> Result<PathBuf, String> {
    let updater_exe = crate::bridges::stable_cockpit_mcp_exe_path()
        .filter(|p| p.is_file())
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "No se pudo resolver binario actual para `--apply-update`.".to_string())?;

    let mut cmd = Command::new(&updater_exe);
    cmd.arg("--apply-update")
        .arg("--repo-root")
        .arg(repo_root);
    if skip_tests {
        cmd.arg("--skip-tests");
    }
    if !launch_after_build {
        cmd.arg("--no-launch");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Intentar CREATE_BREAKAWAY_FROM_JOB (0x0100_0000) para sobrevivir al cierre del Job Object
        // padre (cockpit-mcp / sesión CLI); fallback a CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
        if cmd.spawn().is_err() {
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
            cmd.spawn().map_err(|e| {
                format!("Falló lanzar `{}` --apply-update: {e}", updater_exe.display())
            })?;
        }
    }

    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        cmd.spawn()
            .map_err(|e| format!("Falló lanzar `{}` --apply-update: {e}", updater_exe.display()))?;
    }

    Ok(crate::skills::app_data_dir().join("self-update.log"))
}

fn append_log(log_path: &Path, line: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{line}");
    }
}

fn reset_log(log_path: &Path, header: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(log_path, format!("{header}\n"));
}

pub(crate) fn compute_cargo_jobs(free_ram_gb: f64, cpu_count: usize) -> usize {
    if free_ram_gb >= 6.0 {
        cpu_count.saturating_sub(2).clamp(2, 4)
    } else {
        2
    }
}

fn detect_free_ram_gb() -> f64 {
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
    );
    let avail = sys.available_memory();
    if avail > 0 {
        ((avail as f64 / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0
    } else {
        4.0
    }
}

pub(crate) fn exe_within_repo(exe: &Path, repo_root: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        let raw = s.to_string_lossy().replace('/', "\\");
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        stripped.trim_end_matches('\\').to_ascii_lowercase()
    };
    let e = norm(exe);
    let r = norm(repo_root);
    !r.is_empty() && (e == r || e.starts_with(&format!("{r}\\")))
}

fn stop_repo_orchestrator_ui(repo_root: &Path, mac_app_bundle: Option<&Path>, log_path: &Path) {
    let self_pid = std::process::id();
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );
    for (pid_obj, proc_) in sys.processes() {
        let pid = pid_obj.as_u32();
        if pid == 0 || pid == self_pid {
            continue;
        }
        let name = proc_.name().to_string_lossy().to_ascii_lowercase();
        let is_gui_name = name.starts_with("orchestrator-ui") || name.starts_with("cockpit");
        let is_mcp_shim = name.contains("cockpit-mcp")
            || name.contains("cockpit-exec")
            || name.contains("cockpit-shim")
            || proc_
                .cmd()
                .iter()
                .any(|a| a.to_string_lossy().contains("--mcp-bridge"));
        if !is_gui_name || is_mcp_shim {
            continue;
        }
        if let Some(exe) = proc_.exe()
            && (exe_within_repo(exe, repo_root)
                || mac_app_bundle.is_some_and(|bundle| exe_within_repo(exe, bundle)))
        {
            append_log(log_path, &format!("Stopping PID {pid} ({})", exe.display()));
            let _ = proc_.kill();
        }
    }
}

#[cfg(target_os = "macos")]
fn locate_macos_cockpit_bundle() -> Option<PathBuf> {
    let system_app = PathBuf::from("/Applications/Cockpit.app");
    if system_app.join("Contents/MacOS").is_dir() {
        return Some(system_app);
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join("Applications/Cockpit.app"))
        .filter(|p| p.join("Contents/MacOS").is_dir())
}

#[cfg(target_os = "macos")]
fn sync_macos_app_bundle(exe_path: &Path, log_path: &Path) -> Result<Option<PathBuf>, String> {
    let Some(bundle) = locate_macos_cockpit_bundle() else { return Ok(None); };
    super::ota::stage_mac_rebuild(&bundle, exe_path, log_path)?;
    Ok(Some(bundle))
}

fn is_valid_rustc_wrapper(raw: &std::ffi::OsStr) -> bool {
    let trimmed = raw.to_string_lossy();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        return false;
    }
    let p = Path::new(trimmed);
    if p.is_file() {
        return true;
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(trimmed).is_file() {
                return true;
            }
            #[cfg(windows)]
            if !trimmed.to_ascii_lowercase().ends_with(".exe")
                && dir.join(format!("{trimmed}.exe")).is_file()
            {
                return true;
            }
        }
    }
    false
}

#[cfg(windows)]
fn detect_windows_lld_link() -> Option<(bool, PathBuf)> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("lld-link.exe");
            if candidate.is_file() {
                return Some((true, candidate));
            }
        }
    }
    let default_llvm = PathBuf::from(r"C:\Program Files\LLVM\bin\lld-link.exe");
    if default_llvm.is_file() {
        return Some((false, default_llvm));
    }
    None
}

fn run_cargo_step(repo_root: &Path, args: &[String], log_path: &Path) -> i32 {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(repo_root)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let user_wrapper_valid = std::env::var_os("RUSTC_WRAPPER")
        .is_some_and(|w| is_valid_rustc_wrapper(&w));
    let cargo_wrapper_valid = std::env::var_os("CARGO_BUILD_RUSTC_WRAPPER")
        .is_some_and(|w| is_valid_rustc_wrapper(&w));
    if !user_wrapper_valid {
        cmd.env_remove("RUSTC_WRAPPER");
    }
    if !cargo_wrapper_valid {
        cmd.env_remove("CARGO_BUILD_RUSTC_WRAPPER");
    }
    if !user_wrapper_valid
        && !cargo_wrapper_valid
        && let Some(sccache) = crate::offload::detect_sccache_path()
    {
        cmd.env("RUSTC_WRAPPER", sccache);
    }

    #[cfg(windows)]
    if std::env::var_os("RUSTFLAGS").is_none()
        && std::env::var_os("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER").is_none()
        && let Some((in_path, lld_path)) = detect_windows_lld_link()
    {
        if in_path {
            cmd.env("RUSTFLAGS", "-C linker=lld-link.exe");
        } else {
            cmd.env("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER", lld_path);
        }
    }

    if std::env::var_os("CARGO_PROFILE_RELEASE_LTO").is_none() {
        cmd.env("CARGO_PROFILE_RELEASE_LTO", "false");
    }
    if std::env::var_os("CARGO_PROFILE_RELEASE_CODEGEN_UNITS").is_none() {
        cmd.env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "16");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !stdout.trim().is_empty() {
                append_log(log_path, stdout.trim_end());
            }
            if !stderr.trim().is_empty() {
                append_log(log_path, stderr.trim_end());
            }
            out.status.code().unwrap_or(1)
        }
        Err(e) => {
            append_log(log_path, &format!("Failed to launch cargo: {e}"));
            127
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn atomic_swap_binary(src: &Path, dest: &Path, backup_prefix: &str, log_path: &Path) -> Result<(), String> {
    let Some(parent) = dest.parent() else {
        return Err(format!("Destino sin carpeta padre: {}", dest.display()));
    };
    fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;

    let ext = if cfg!(windows) { ".exe" } else { "" };
    let pid = std::process::id();
    let ts = chrono::Local::now().format("%Y%m%d%H%M%S");
    let staging = parent.join(format!("{backup_prefix}.staging.{pid}{ext}"));
    let backup = parent.join(format!("{backup_prefix}.old.{ts}{ext}"));

    // Best-effort cleanup of stale .old.* backups from prior updates.
    if let Ok(entries) = fs::read_dir(parent) {
        let old_pat = format!("{backup_prefix}.old.");
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with(&old_pat) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fs::copy(src, &staging).map_err(|e| format!("copy staging: {e}"))?;
    let had_dest = dest.exists();
    if had_dest {
        if let Err(e) = fs::rename(dest, &backup) {
            let _ = fs::remove_file(&staging);
            return Err(format!("rename old dest: {e}"));
        }
    }
    if let Err(e) = fs::rename(&staging, dest) {
        if had_dest && backup.exists() && !dest.exists() {
            let _ = fs::rename(&backup, dest);
        }
        let _ = fs::remove_file(&staging);
        return Err(format!("rename staging -> dest: {e}"));
    }
    if had_dest {
        let _ = fs::remove_file(&backup);
    }
    append_log(log_path, &format!("Synced binary -> {}", dest.display()));
    Ok(())
}

fn cleanup_old_release_binaries(release_dir: &Path) {
    let Ok(entries) = fs::read_dir(release_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_old_bin = (name.starts_with("orchestrator-ui.old")
            || name.starts_with("cockpit.old")
            || name.starts_with("cockpit.exe.old")
            || name.starts_with("cockpit-mcp.old")
            || name.starts_with("cockpit-exec.old")
            || name.starts_with("cockpit-shim.old"))
            && (name.ends_with(".exe") || !cfg!(windows));
        if is_old_bin || name.ends_with(".bak") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn sync_global_agy_mcp(stable_mcp_exe: &Path, log_path: &Path) {
    let agy_bin: Option<PathBuf> = {
        #[cfg(windows)]
        {
            std::env::var_os("LOCALAPPDATA")
                .map(|l| PathBuf::from(l).join("agy").join("bin").join("agy.exe"))
                .filter(|p| p.is_file())
                .or_else(|| {
                    std::env::var_os("PATH").and_then(|paths| {
                        std::env::split_paths(&paths)
                            .map(|dir| dir.join("agy.exe"))
                            .find(|p| p.is_file())
                    })
                })
        }
        #[cfg(not(windows))]
        {
            crate::agent_runner::find_unix_cli_path("agy")
        }
    };
    let Some(agy_exe) = agy_bin else {
        return;
    };
    let mut cmd = Command::new(&agy_exe);
    cmd.args([
        "mcp",
        "add",
        "--type",
        "stdio",
        "cockpit",
        &stable_mcp_exe.to_string_lossy(),
        "--mcp-bridge",
        "--pc-control",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(out) => {
            let s = String::from_utf8_lossy(&out.stdout);
            let e = String::from_utf8_lossy(&out.stderr);
            if !s.trim().is_empty() {
                append_log(log_path, s.trim());
            }
            if !e.trim().is_empty() {
                append_log(log_path, e.trim());
            }
        }
        Err(err) => append_log(log_path, &format!("agy mcp add failed: {err}")),
    }
}

#[cfg(windows)]
fn refresh_shell_icon_cache() {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(
            w_event_id: i32,
            u_flags: u32,
            dw_item1: *const std::ffi::c_void,
            dw_item2: *const std::ffi::c_void,
        );
    }
    unsafe {
        SHChangeNotify(0x0800_0000, 0, std::ptr::null(), std::ptr::null());
    }
}

#[cfg(not(windows))]
fn refresh_shell_icon_cache() {}

/// Ejecuta la actualización release completa (`--apply-update`) sin PowerShell.
pub fn run_self_update_cli(args: &[String]) -> i32 {
    let opts = match parse_self_update_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };

    let data_dir = crate::skills::app_data_dir();
    let log_path = data_dir.join("self-update.log");
    let now = chrono::Local::now().to_rfc3339();
    reset_log(
        &log_path,
        &format!("=== Cockpit Self-Update (native Rust) started {now} ==="),
    );
    append_log(&log_path, &format!("Repo: {}", opts.repo_root.display()));

    std::thread::sleep(Duration::from_millis(600));

    let free_ram_gb = detect_free_ram_gb();
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let cargo_jobs = compute_cargo_jobs(free_ram_gb, cpus);

    if !opts.skip_tests {
        append_log(
            &log_path,
            &format!("Running cargo test (-j {cargo_jobs}, --test-threads=2)..."),
        );
        let test_args: Vec<String> = [
            "test",
            "-p",
            "orchestrator-core",
            "-p",
            "cockpit-predictive",
            "-p",
            "orchestrator-runtime",
            "--lib",
            "-j",
            &cargo_jobs.to_string(),
            "--",
            "--test-threads=2",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let rc = run_cargo_step(&opts.repo_root, &test_args, &log_path);
        append_log(&log_path, &format!("TEST_EXIT={rc}"));
        if rc != 0 {
            append_log(&log_path, "ABORTED: tests failed.");
            return rc;
        }
    } else {
        append_log(&log_path, "Skipping cargo test (--skip-tests passed; already verified).");
    }

    let release_dir = opts.repo_root.join("target").join("release");
    let bin_name = if cfg!(windows) {
        "orchestrator-ui.exe"
    } else {
        "orchestrator-ui"
    };
    let exe_path = release_dir.join(bin_name);
    let ts_suffix = chrono::Local::now().format("%Y%m%d%H%M%S");
    let old_exe_path = release_dir.join(if cfg!(windows) {
        format!("orchestrator-ui.old.{ts_suffix}.exe")
    } else {
        format!("orchestrator-ui.old.{ts_suffix}")
    });
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut renamed_old = false;

    #[cfg(windows)]
    {
        cleanup_old_release_binaries(&release_dir);
        if exe_path.exists() {
            match fs::rename(&exe_path, &old_exe_path) {
                Ok(()) => {
                    renamed_old = true;
                    append_log(
                        &log_path,
                        &format!(
                            "Moved running exe to {} for zero-downtime build.",
                            old_exe_path.file_name().and_then(|n| n.to_str()).unwrap_or("orchestrator-ui.old.exe")
                        ),
                    );
                }
                Err(e) if !opts.launch_after_build => {
                    append_log(
                        &log_path,
                        &format!(
                            "ABORTED (--no-launch): could not rename running exe ({e}); leaving open GUI untouched."
                        ),
                    );
                    return 1;
                }
                Err(e) => {
                    append_log(
                        &log_path,
                        &format!("Could not rename running exe ({e}); stopping GUI before build."),
                    );
                    stop_repo_orchestrator_ui(&opts.repo_root, None, &log_path);
                    std::thread::sleep(Duration::from_millis(600));
                }
            }
        }
    }

    append_log(
        &log_path,
        &format!("Building release binary (-j {cargo_jobs}, free RAM {free_ram_gb:.1}GB)..."),
    );
    let mut build_args: Vec<String> = vec![
        "build".into(),
        "-p".into(),
        "orchestrator-runtime".into(),
        "--bin".into(),
        "cockpit-mcp".into(),
        "-p".into(),
        "cockpit-cli-shims".into(),
        "--bin".into(),
        "cockpit-exec".into(),
    ];
    #[cfg(windows)]
    {
        build_args.push("--bin".into());
        build_args.push("cockpit-shim".into());
    }
    build_args.extend([
        "-p".into(),
        "orchestrator-ui".into(),
        "--bin".into(),
        "orchestrator-ui".into(),
        "--release".into(),
        "-j".into(),
        cargo_jobs.to_string(),
    ]);
    let build_rc = run_cargo_step(&opts.repo_root, &build_args, &log_path);
    append_log(&log_path, &format!("BUILD_EXIT={build_rc}"));
    if build_rc != 0 {
        if renamed_old && old_exe_path.exists() && !exe_path.exists() {
            let _ = fs::rename(&old_exe_path, &exe_path);
        }
        append_log(&log_path, "ABORTED: release build failed.");
        return build_rc;
    }

    #[cfg(not(target_os = "macos"))]
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cockpit_alias_synced = false;
    #[cfg(not(target_os = "macos"))]
    let cockpit_alias = release_dir.join("Cockpit.exe");
    #[cfg(windows)]
    if cockpit_alias.exists() {
        match atomic_swap_binary(&exe_path, &cockpit_alias, "Cockpit", &log_path) {
            Ok(()) => cockpit_alias_synced = true,
            Err(e) => append_log(&log_path, &format!("Could not sync Cockpit.exe alias ({e})")),
        }
    }

    #[cfg(target_os = "macos")]
    let mac_app_bundle = match sync_macos_app_bundle(&exe_path, &log_path) {
        Ok(bundle) => bundle,
        Err(e) => {
            append_log(&log_path, &format!("ABORTED: macOS update failed before relaunch: {e}"));
            return 1;
        }
    };
    #[cfg(not(target_os = "macos"))]
    let mac_app_bundle: Option<PathBuf> = None;

    #[cfg(target_os = "macos")]
    let stable_mcp_exe = match &mac_app_bundle {
        Some(bundle) => match super::ota::mac_bundle_executable(bundle) {
            Ok(exe) => exe,
            Err(error) => {
                append_log(&log_path, &format!("ABORTED: {error}"));
                return 1;
            }
        },
        None => exe_path.clone(),
    };
    #[cfg(not(target_os = "macos"))]
    let stable_mcp_exe = {
        let stable_mcp_target = crate::bridges::stable_cockpit_mcp_target();
        let slim_mcp_src = release_dir.join(if cfg!(windows) {
            "cockpit-mcp.exe"
        } else {
            "cockpit-mcp"
        });
        let mcp_src = if slim_mcp_src.is_file() {
            &slim_mcp_src
        } else {
            &exe_path
        };
        let mcp_path = match atomic_swap_binary(mcp_src, &stable_mcp_target, "cockpit-mcp", &log_path) {
            Ok(()) => stable_mcp_target,
            Err(e) => {
                append_log(
                    &log_path,
                    &format!("Stable MCP deploy fallback to release exe ({e})"),
                );
                mcp_src.clone()
            }
        };
        #[cfg(windows)]
        {
            let exec_src = release_dir.join("cockpit-exec.exe");
            if exec_src.is_file() {
                let stable_exec = crate::bridges::stable_cockpit_exec_target();
                if let Err(e) = atomic_swap_binary(&exec_src, &stable_exec, "cockpit-exec", &log_path)
                {
                    append_log(&log_path, &format!("Stable cockpit-exec deploy failed ({e})"));
                }
            }
            let shim_src = release_dir.join("cockpit-shim.exe");
            let stable_shim = crate::bridges::stable_cockpit_shim_target();
            let active_shim = if shim_src.is_file() {
                match atomic_swap_binary(&shim_src, &stable_shim, "cockpit-shim", &log_path) {
                    Ok(()) => Some(stable_shim),
                    Err(e) => {
                        append_log(&log_path, &format!("Stable CLI shim deploy failed ({e})"));
                        Some(shim_src)
                    }
                }
            } else {
                None
            };
            crate::cli_filter::refresh_windows_cli_shims_in(
                &crate::cli_filter::cli_shims_dir(),
                active_shim.as_deref(),
                true,
            );
        }
        mcp_path
    };

    if opts.launch_after_build {
        append_log(
            &log_path,
            &format!(
                "Stopping old orchestrator-ui*/Cockpit* scoped to {} (keeping --mcp-bridge alive)...",
                opts.repo_root.display()
            ),
        );
        stop_repo_orchestrator_ui(&opts.repo_root, mac_app_bundle.as_deref(), &log_path);
        std::thread::sleep(Duration::from_millis(800));
        cleanup_old_release_binaries(&release_dir);
    } else {
        cleanup_old_release_binaries(&release_dir);
        append_log(
            &log_path,
            "Keeping current Cockpit GUI open (--no-launch); close and reopen to use the new build.",
        );
    }

    let pruned = crate::workspace_state::prune_after_release_build(
        &opts.repo_root,
        crate::resource_guard::is_low_disk_pressure(),
    );
    if pruned > 0 {
        append_log(&log_path, &format!("Pruned {pruned} stale release build artifact(s)."));
    }

    if opts.sync_global_mcp {
        sync_global_agy_mcp(&stable_mcp_exe, &log_path);
        crate::bridges::sanitize_antigravity_mcp_config();
    }

    refresh_shell_icon_cache();

    if opts.launch_after_build {
        #[cfg(target_os = "macos")]
        if let Some(ref bundle) = mac_app_bundle {
            append_log(
                &log_path,
                &format!("Launching updated macOS Cockpit bundle ({})...", bundle.display()),
            );
            if let Err(e) = Command::new("open")
                .arg("-n")
                .arg(bundle)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                append_log(&log_path, &format!("Failed launching macOS bundle: {e}"));
            }
        } else {
            append_log(
                &log_path,
                &format!("Launching updated Cockpit GUI ({})...", exe_path.display()),
            );
            if let Err(e) = Command::new(&exe_path)
                .current_dir(&opts.repo_root)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                append_log(&log_path, &format!("Failed launching updated GUI: {e}"));
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let launch_target = if cockpit_alias_synced && cockpit_alias.exists() {
                &cockpit_alias
            } else {
                &exe_path
            };
            append_log(
                &log_path,
                &format!("Launching updated Cockpit GUI ({})...", launch_target.display()),
            );
            let mut launch = Command::new(launch_target);
            launch
                .current_dir(&opts.repo_root)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                launch.creation_flags(0x0000_0200); // CREATE_NEW_PROCESS_GROUP
            }
            if let Err(e) = launch.spawn() {
                append_log(&log_path, &format!("Failed launching updated GUI: {e}"));
            }
        }
    }

    let done_ts = chrono::Local::now().to_rfc3339();
    append_log(
        &log_path,
        &format!("=== Cockpit Self-Update completed {done_ts} ==="),
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_self_update_args_handles_flags() {
        let opts = parse_self_update_args(&[
            "--repo-root".into(),
            r"C:\repo\agent-orchestrator".into(),
            "--skip-tests".into(),
            "--no-launch".into(),
            "--no-sync-mcp".into(),
        ])
        .unwrap();
        assert_eq!(opts.repo_root, PathBuf::from(r"C:\repo\agent-orchestrator"));
        assert!(opts.skip_tests);
        assert!(!opts.launch_after_build);
        assert!(!opts.sync_global_mcp);
    }

    #[test]
    fn compute_cargo_jobs_adapts_to_ram_and_cpus() {
        assert_eq!(compute_cargo_jobs(3.5, 16), 2);
        assert_eq!(compute_cargo_jobs(8.0, 2), 2);
        assert_eq!(compute_cargo_jobs(8.0, 4), 2);
        assert_eq!(compute_cargo_jobs(8.0, 6), 4);
        assert_eq!(compute_cargo_jobs(16.0, 16), 4);
    }

    #[test]
    fn exe_within_repo_prevents_prefix_confusion() {
        assert!(exe_within_repo(
            Path::new(r"C:\repo\agent-orchestrator\target\release\orchestrator-ui.exe"),
            Path::new(r"C:\repo\agent-orchestrator"),
        ));
        assert!(!exe_within_repo(
            Path::new(r"C:\repo\agent-orchestrator-beta\target\release\orchestrator-ui.exe"),
            Path::new(r"C:\repo\agent-orchestrator"),
        ));
    }
}
