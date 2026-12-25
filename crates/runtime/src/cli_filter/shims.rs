//! Shims automáticos de PATH y ejecutor directo `--filter-exec` sin recursión.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::core::filter_cli_output;

/// Herramientas CLI envueltas por los shims automáticos de PATH.
pub const SHIMMED_CLI_TOOLS: &[&str] = &[
    "cargo", "git", "npm", "pnpm", "yarn", "pytest", "vitest", "jest", "tsc", "go", "eslint",
    "ruff", "mypy", "pyright", "biome",
];

/// Devuelve `true` cuando el comando CLI produce salida ruidosa segura de filtrar
/// (nunca filtra flags de máquina como `--json`, `--porcelain`, `-z` ni `git diff`).
pub fn should_filter_cli_command(program: &str, args: &[String]) -> bool {
    let base = Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    let has_machine_flag = args.iter().any(|a| {
        let low = a.to_ascii_lowercase();
        low.contains("--json")
            || low.contains("--message-format=json")
            || low.contains("--porcelain")
            || low == "-z"
            || low == "--short"
    });
    if has_machine_flag {
        return false;
    }
    let first = args
        .first()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match base.as_str() {
        "cargo" => matches!(first.as_str(), "test" | "check" | "build" | "clippy"),
        "git" => first == "status",
        "npm" | "pnpm" | "yarn" => {
            matches!(first.as_str(), "test" | "install" | "ci")
                || (first == "run"
                    && args
                        .get(1)
                        .is_some_and(|s| matches!(s.as_str(), "test" | "build" | "lint" | "check")))
        }
        "pytest" | "vitest" | "jest" | "tsc" | "eslint" | "ruff" | "mypy" | "pyright" | "biome" => {
            true
        }
        "go" => matches!(first.as_str(), "test" | "build" | "vet"),
        _ => false,
    }
}

/// Directorio donde Cockpit genera los shims CLI automáticos (`cli_shims`).
pub fn cli_shims_dir() -> PathBuf {
    crate::skills::app_data_dir().join("cli_shims")
}

fn paths_same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let trimmed = s.trim_end_matches('/');
        if cfg!(windows) {
            trimmed.to_ascii_lowercase()
        } else {
            trimmed.to_string()
        }
    };
    norm(a) == norm(b)
}

/// Elimina `excluded_dir` de una variable `PATH` para evitar invocaciones recursivas.
pub fn cleaned_path_excluding_dir(
    path_var: Option<&std::ffi::OsStr>,
    excluded_dir: &Path,
) -> std::ffi::OsString {
    let kept: Vec<PathBuf> = path_var
        .map(|p| {
            std::env::split_paths(p)
                .filter(|dir| !dir.as_os_str().is_empty() && !paths_same_dir(dir, excluded_dir))
                .collect()
        })
        .unwrap_or_default();
    std::env::join_paths(kept).unwrap_or_default()
}

/// Resuelve el binario real de `program` recorriendo `PATH` y omitiendo `excluded_dir`.
pub fn resolve_real_program_excluding_dir(
    program: &str,
    path_var: Option<&std::ffi::OsStr>,
    excluded_dir: &Path,
) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }
    let raw_path = Path::new(program);
    if program.contains('/') || program.contains('\\') {
        return raw_path.is_file().then(|| raw_path.to_path_buf());
    }
    let path_var = path_var?;
    let has_ext = raw_path.extension().is_some();
    for dir in std::env::split_paths(path_var) {
        if dir.as_os_str().is_empty() || paths_same_dir(&dir, excluded_dir) {
            continue;
        }
        #[cfg(target_os = "windows")]
        {
            if has_ext {
                let candidate = dir.join(program);
                if candidate.is_file() {
                    return Some(candidate);
                }
            } else {
                for ext in ["exe", "com", "cmd", "bat"] {
                    let candidate = dir.join(format!("{program}.{ext}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = has_ext;
            let candidate = dir.join(program);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[allow(dead_code)]
pub(super) fn format_cli_shim_script(
    tool: &str,
    exe_path: &Path,
    real_tool: &Path,
    windows_cmd: bool,
) -> String {
    if windows_cmd {
        let exe = exe_path.to_string_lossy();
        let real = real_tool.to_string_lossy();
        format!(
            "@echo off\r\nif \"%COCKPIT_FILTER_ACTIVE%\"==\"1\" goto :direct\r\nif not exist \"{exe}\" goto :direct\r\n\"{exe}\" --filter-exec {tool} %*\r\nexit /b %ERRORLEVEL%\r\n:direct\r\n\"{real}\" %*\r\nexit /b %ERRORLEVEL%\r\n"
        )
    } else {
        let exe = exe_path.to_string_lossy().replace('\\', "/");
        let real = real_tool.to_string_lossy().replace('\\', "/");
        format!(
            "#!/bin/sh\nif [ \"${{COCKPIT_FILTER_ACTIVE:-0}}\" = \"1\" ] || [ ! -x \"{exe}\" ]; then\n  exec \"{real}\" \"$@\"\nfi\nexec \"{exe}\" --filter-exec {tool} \"$@\"\n"
        )
    }
}

#[allow(dead_code)]
fn write_file_if_changed(path: &Path, content: &str, make_executable: bool) -> bool {
    if let Ok(existing) = std::fs::read_to_string(path)
        && existing == content
    {
        return true;
    }
    if crate::workspace_state::atomic_write_bytes(path, content.as_bytes()).is_err() {
        return false;
    }
    #[cfg(unix)]
    if make_executable {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    let _ = make_executable;
    true
}

const SHIM_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(60);

static SHIM_CACHE: std::sync::OnceLock<
    std::sync::Mutex<Option<(std::time::Instant, Option<PathBuf>)>>,
> = std::sync::OnceLock::new();

#[cfg(any(target_os = "windows", test))]
pub(super) fn locate_windows_cli_shim_exe(current_exe: &Path) -> Option<PathBuf> {
    let stem = current_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());
    if matches!(stem.as_deref(), Some("cockpit-shim" | "cockpit_shim")) && current_exe.is_file() {
        return Some(current_exe.to_path_buf());
    }
    if let Some(parent) = current_exe.parent() {
        for name in ["cockpit-shim.exe", "cockpit_shim.exe"] {
            let candidate = parent.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    #[cfg(all(target_os = "windows", not(test)))]
    {
        let stable = crate::bridges::stable_cockpit_shim_target();
        if stable.is_file() {
            return Some(stable);
        }
    }
    None
}

#[cfg(target_os = "windows")]
static SHIM_CAP_CACHE: std::sync::OnceLock<
    std::sync::Mutex<
        std::collections::HashMap<(PathBuf, u64, Option<std::time::SystemTime>), bool>,
    >,
> = std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
pub(super) fn binary_supports_cli_shims(exe: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(exe) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    let key = (exe.to_path_buf(), meta.len(), meta.modified().ok());
    let cache = SHIM_CAP_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(&ok) = guard.get(&key)
    {
        return ok;
    }
    use std::os::windows::process::CommandExt;
    let ok = std::process::Command::new(exe)
        .arg("--supports-cli-shims")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .status()
        .is_ok_and(|s| s.success());
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 32 {
            guard.clear();
        }
        guard.insert(key, ok);
    }
    ok
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn remove_windows_exe_shims(dir: &Path) {
    for &tool in SHIMMED_CLI_TOOLS {
        let _ = std::fs::remove_file(dir.join(format!("{tool}.exe")));
    }
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn refresh_windows_cli_shims_in(
    dir: &Path,
    shim_exe: Option<&Path>,
    verify_exec: bool,
) -> bool {
    if let Some(cache) = SHIM_CACHE.get()
        && let Ok(mut guard) = cache.lock()
    {
        *guard = None;
    }
    remove_stale_batch_shims(dir);
    let valid_source = shim_exe.filter(|p| {
        if !p.is_file() {
            return false;
        }
        #[cfg(target_os = "windows")]
        if verify_exec && !binary_supports_cli_shims(p) {
            return false;
        }
        #[cfg(not(target_os = "windows"))]
        let _ = verify_exec;
        true
    });
    if let Some(source) = valid_source
        && let Some(path_var) = std::env::var_os("PATH")
        && sync_windows_cli_shims(dir, source, Some(path_var.as_os_str()))
    {
        return true;
    }
    remove_windows_exe_shims(dir);
    false
}

#[cfg(any(target_os = "windows", test))]
fn remove_stale_batch_shims(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
            {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn exe_matches_source(src: &Path, dst: &Path) -> bool {
    let (Ok(src_meta), Ok(dst_meta)) = (std::fs::metadata(src), std::fs::metadata(dst)) else {
        return false;
    };
    if !dst_meta.is_file() || src_meta.len() != dst_meta.len() {
        return false;
    }
    match (src_meta.modified(), dst_meta.modified()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn install_windows_shim_exe(src: &Path, dst: &Path) -> bool {
    if exe_matches_source(src, dst) {
        return true;
    }
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    if std::fs::hard_link(src, dst).is_ok() {
        return true;
    }
    std::fs::copy(src, dst).is_ok()
}

#[cfg(any(target_os = "windows", test))]
pub(super) fn sync_windows_cli_shims(
    dir: &Path,
    source_exe: &Path,
    path_var: Option<&std::ffi::OsStr>,
) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    remove_stale_batch_shims(dir);
    let Some(path_var) = path_var else {
        return false;
    };
    let mut installed_any = false;
    for &tool in SHIMMED_CLI_TOOLS {
        let shim_path = dir.join(format!("{tool}.exe"));
        if resolve_real_program_excluding_dir(tool, Some(path_var), dir).is_some() {
            installed_any |= install_windows_shim_exe(source_exe, &shim_path);
        } else if shim_path.exists() {
            let _ = std::fs::remove_file(&shim_path);
        }
    }
    installed_any
}

/// Crea o actualiza shims nativos `.exe` en Windows (enlazados a `cockpit-shim.exe` CUI
/// para mantener ejecución síncrona y `$LASTEXITCODE` en PowerShell sin `.cmd`) y shims POSIX en macOS/Linux.
pub fn ensure_cli_shim_dir() -> Option<PathBuf> {
    let cache = SHIM_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if !cfg!(test)
        && let Ok(guard) = cache.lock()
        && let Some((checked_at, cached)) = guard.as_ref()
        && checked_at.elapsed() < SHIM_CACHE_TTL
    {
        return cached.clone();
    }
    #[cfg(target_os = "windows")]
    let result = {
        let dir = cli_shims_dir();
        remove_stale_batch_shims(&dir);
        let synced = (|| {
            let current_exe = std::env::current_exe().ok()?;
            let stable_target = crate::bridges::stable_cockpit_shim_target();
            let mut source_exe: Option<PathBuf> = None;
            if let Some(cand) = locate_windows_cli_shim_exe(&current_exe)
                && binary_supports_cli_shims(&cand)
            {
                let synced_bin = if cand == stable_target {
                    cand
                } else {
                    crate::bridges::sync_stable_binary(&cand, &stable_target, "cockpit-shim", false)
                };
                if binary_supports_cli_shims(&synced_bin) {
                    source_exe = Some(synced_bin);
                }
            }
            if source_exe.is_none()
                && stable_target.is_file()
                && binary_supports_cli_shims(&stable_target)
            {
                source_exe = Some(stable_target);
            }
            let source_exe = source_exe?;
            let current_path = std::env::var_os("PATH")?;
            sync_windows_cli_shims(&dir, &source_exe, Some(current_path.as_os_str()))
                .then_some(dir.clone())
        })();
        if synced.is_none() {
            remove_windows_exe_shims(&dir);
        }
        synced
    };
    #[cfg(not(target_os = "windows"))]
    let result = (|| {
        let exe = std::env::current_exe().ok()?;
        let stem = exe.file_stem()?.to_string_lossy().to_ascii_lowercase();
        if !(stem.contains("orchestrator-ui") || stem == "cockpit" || stem == "cockpit-mcp")
            || !exe.is_file()
        {
            return None;
        }
        // Prefer headless `cockpit-mcp` on macOS/Linux too to avoid launching the full GPUI binary.
        let shim_exe = exe
            .parent()
            .map(|p| p.join("cockpit-mcp"))
            .filter(|p| p.is_file())
            .or_else(|| {
                let stable = crate::skills::app_data_dir().join("bin").join("cockpit-mcp");
                stable.is_file().then_some(stable)
            })
            .unwrap_or(exe);
        let dir = cli_shims_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let current_path = std::env::var_os("PATH")?;

        let mut installed_any = false;
        for &tool in SHIMMED_CLI_TOOLS {
            let posix_path = dir.join(tool);
            if let Some(real_tool) =
                resolve_real_program_excluding_dir(tool, Some(current_path.as_os_str()), &dir)
            {
                let posix_body = format_cli_shim_script(tool, &shim_exe, &real_tool, false);
                installed_any |= write_file_if_changed(&posix_path, &posix_body, true);
            } else {
                let _ = std::fs::remove_file(&posix_path);
            }
        }
        installed_any.then_some(dir)
    })();
    if !cfg!(test)
        && let Ok(mut guard) = cache.lock()
    {
        *guard = Some((std::time::Instant::now(), result.clone()));
    }
    result
}

/// Antepondrá `cli_shims` a `existing_path` (deduplicado) cuando los shims estén activos.
pub fn prepend_cli_shims_to_path(
    existing_path: Option<&std::ffi::OsStr>,
) -> Option<std::ffi::OsString> {
    if cfg!(test)
        || std::env::var("COCKPIT_DISABLE_HOOKS").ok().as_deref() == Some("1")
        || std::env::var("COCKPIT_FILTER_ACTIVE").ok().as_deref() == Some("1")
    {
        return None;
    }
    let shim_dir = ensure_cli_shim_dir()?;
    let mut dirs = vec![shim_dir.clone()];
    if let Some(existing) = existing_path {
        for dir in std::env::split_paths(existing) {
            if !dir.as_os_str().is_empty() && !paths_same_dir(&dir, &shim_dir) {
                dirs.push(dir);
            }
        }
    }
    std::env::join_paths(dirs).ok()
}

// A redirected build log is an artifact. The chat preview may be shortened,
// but file output must keep the original streams, ordering and exit status.
#[cfg(windows)]
pub(super) fn is_disk_file_handle(stream: impl std::os::windows::io::AsHandle) -> bool {
    use std::os::windows::io::AsRawHandle as _;
    const FILE_TYPE_DISK: u32 = 0x0001;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileType(h_file: *mut std::ffi::c_void) -> u32;
    }
    let raw = stream.as_handle().as_raw_handle();
    !raw.is_null() && unsafe { GetFileType(raw) } == FILE_TYPE_DISK
}

fn writing_log_file() -> bool {
    #[cfg(unix)]
    fn regular(stream: impl std::os::fd::AsFd) -> bool {
        stream
            .as_fd()
            .try_clone_to_owned()
            .map(std::fs::File::from)
            .and_then(|f| f.metadata())
            .is_ok_and(|m| m.is_file())
    }
    #[cfg(windows)]
    fn regular(stream: impl std::os::windows::io::AsHandle) -> bool {
        // On Windows `File::metadata().is_file()` returns `true` for anonymous pipes
        // (`FILE_TYPE_PIPE`), which broke CLI filtering for every piped agent shell.
        is_disk_file_handle(stream)
    }
    #[cfg(not(any(unix, windows)))]
    fn regular<T>(_: T) -> bool {
        false
    }
    regular(std::io::stdout()) || regular(std::io::stderr())
}

/// Ejecuta un subproceso directamente con filtrado determinista de salidas y registra ahorros reales en telemetría.
pub fn run_cli_filter_exec(args: &[String]) -> i32 {
    let Some((prog, rest)) = args.split_first() else {
        eprintln!("Usage: orchestrator-ui --filter-exec <program> [args...]");
        return 2;
    };
    let shim_dir = cli_shims_dir();
    let raw_path = std::env::var_os("PATH");
    let clean_path = cleaned_path_excluding_dir(raw_path.as_deref(), &shim_dir);
    let resolved = resolve_real_program_excluding_dir(prog, raw_path.as_deref(), &shim_dir)
        .unwrap_or_else(|| PathBuf::from(prog));

    let mut cmd = std::process::Command::new(&resolved);
    cmd.args(rest)
        .env("COCKPIT_FILTER_ACTIVE", "1")
        .env("PATH", &clean_path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if !should_filter_cli_command(prog, rest) || writing_log_file() {
        return cmd
            .status()
            .map(|s| s.code().unwrap_or(1))
            .unwrap_or(127);
    }
    let Ok(output) = cmd.output() else {
        eprintln!(
            "cockpit --filter-exec: failed spawning `{}`",
            resolved.display()
        );
        return 127;
    };
    let code = output.status.code().unwrap_or(1);
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let hint = format!("{prog} {}", rest.join(" "));
    let filtered = filter_cli_output(Some(&hint), &combined, Some(3_200));
    if filtered.saved_bytes() >= 256 {
        crate::telemetry::record_token_saving("cli_shim", combined.len(), filtered.text.len(), &hint);
        if output.stdout.is_empty() && !output.stderr.is_empty() {
            eprint!("{}", filtered.text);
            if !filtered.text.ends_with('\n') {
                eprintln!();
            }
        } else {
            print!("{}", filtered.text);
            if !filtered.text.ends_with('\n') {
                println!();
            }
        }
    } else {
        let _ = std::io::stdout().write_all(&output.stdout);
        let _ = std::io::stderr().write_all(&output.stderr);
    }
    code
}
