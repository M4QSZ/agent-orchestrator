//! Resolución multiplataforma de ejecutables CLI (`Windows`, `Linux` y `macOS`),
//! incluyendo wrappers `.cmd` de npm en Windows y rutas de usuario/Homebrew en Unix.
// cockpit-size: Cross-platform Windows/Unix CLI lookup, npm wrapper parsing, and TTL env-keyed caches share private helpers.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use orchestrator_core::AgentKind;

const CLI_CACHE_TTL: Duration = Duration::from_secs(60);
#[cfg(any(unix, target_os = "windows"))]
const CLI_NEG_CACHE_TTL: Duration = Duration::from_secs(3);
const CLI_CACHE_MAX_ENTRIES: usize = 64;

fn cli_env_cache_key(extra: Option<&std::ffi::OsStr>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    extra.hash(&mut hasher);
    std::env::var_os("PATH").hash(&mut hasher);
    #[cfg(unix)]
    std::env::var_os("HOME").hash(&mut hasher);
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA").hash(&mut hasher);
        std::env::var_os("LOCALAPPDATA").hash(&mut hasher);
        std::env::var_os("USERPROFILE").hash(&mut hasher);
        std::env::var_os("ProgramFiles").hash(&mut hasher);
    }
    hasher.finish()
}

/// Verifica la presencia del CLI solicitado antes de lanzar un proceso en Windows, macOS y Linux,
/// devolviendo un mensaje claro con el comando de instalación cuando falta.
pub(super) fn ensure_cli_installed(kind: AgentKind) -> Result<()> {
    let found = {
        #[cfg(target_os = "windows")]
        {
            find_windows_cli_path(kind.executable_name()).is_some()
        }
        #[cfg(unix)]
        {
            is_unix_cli_installed(kind.executable_name())
        }
        #[cfg(not(any(target_os = "windows", unix)))]
        {
            let _ = kind;
            true
        }
    };
    if !found {
        let hint = match kind {
            AgentKind::ClaudeCode => "Instala con: npm install -g @anthropic-ai/claude-code",
            AgentKind::CodexCli => "Instala con: npm install -g @openai/codex",
            AgentKind::Antigravity => "Instala Antigravity CLI (`agy`) y asegúrate de tenerlo en PATH",
            AgentKind::OpenCode => "Instala con: npm install -g opencode-ai",
        };
        bail!(
            "{} CLI (`{}`) no encontrado en este equipo. {hint}",
            kind.display_name(),
            kind.executable_name()
        );
    }
    Ok(())
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NpmCmdTarget {
    NativeExe(PathBuf),
    NodeScript { node_bin: String, script: PathBuf },
}

/// Extrae el binario nativo `.exe` o script `.js` real de un wrapper `.cmd` generado por npm
/// en Windows, evitando abrir `cmd.exe` intermedio.
#[cfg(target_os = "windows")]
pub(super) fn parse_npm_cmd_target(cmd_path: &Path) -> Option<NpmCmdTarget> {
    let body = std::fs::read_to_string(cmd_path).ok()?;
    let dp0 = cmd_path.parent()?;
    for line in body.lines().rev() {
        if let Some(idx) = line.find("node_modules\\") {
            let rest = &line[idx..];
            let end = rest.find('"').unwrap_or(rest.len());
            let rel = &rest[..end];
            let target = dp0.join(rel);
            if !target.is_file() {
                continue;
            }
            let ext = target
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "exe" {
                return Some(NpmCmdTarget::NativeExe(target));
            }
            if matches!(ext.as_str(), "js" | "mjs" | "cjs") {
                let node_local = dp0.join("node.exe");
                let node_bin = if node_local.is_file() {
                    node_local.to_string_lossy().to_string()
                } else {
                    find_windows_cli_path("node")
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| "node.exe".to_string())
                };
                return Some(NpmCmdTarget::NodeScript {
                    node_bin,
                    script: target,
                });
            }
        }
    }
    None
}

/// Resuelve el programa y argumentos efectivos para ejecutar `exe_name` en Windows, Linux o macOS.
pub(crate) fn resolve_executable_for_pty(exe_name: &str, args: &[String]) -> (String, Vec<String>) {
    let (program, mut resolved_args) = if cfg!(test) {
        resolve_executable_prefix_uncached(exe_name)
    } else {
        static CACHE: OnceLock<RwLock<HashMap<(String, u64), (Instant, (String, Vec<String>))>>> =
            OnceLock::new();
        let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
        let env_hash = cli_env_cache_key(None);
        let key = (exe_name.to_string(), env_hash);
        if let Ok(guard) = cache.read()
            && let Some((ts, cached)) = guard.get(&key)
            && ts.elapsed() < CLI_CACHE_TTL
        {
            let (p, mut a) = cached.clone();
            a.extend(args.iter().cloned());
            return (p, a);
        }
        let fresh = resolve_executable_prefix_uncached(exe_name);
        if let Ok(mut guard) = cache.write() {
            if guard.len() >= CLI_CACHE_MAX_ENTRIES {
                guard.retain(|_, (ts, _)| ts.elapsed() < CLI_CACHE_TTL);
                if guard.len() >= CLI_CACHE_MAX_ENTRIES {
                    guard.clear();
                }
            }
            guard.insert(key, (Instant::now(), fresh.clone()));
        }
        fresh
    };
    resolved_args.extend(args.iter().cloned());
    (program, resolved_args)
}

fn resolve_executable_prefix_uncached(exe_name: &str) -> (String, Vec<String>) {
    #[cfg(target_os = "windows")]
    {
        if let Some(resolved) = find_windows_cli_path(exe_name) {
            let ext = resolved
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let resolved_str = resolved.to_string_lossy().to_string();
            return match ext.as_str() {
                "cmd" | "bat" => {
                    match parse_npm_cmd_target(&resolved) {
                        Some(NpmCmdTarget::NativeExe(bin)) => {
                            return (bin.to_string_lossy().to_string(), Vec::new());
                        }
                        Some(NpmCmdTarget::NodeScript { node_bin, script }) => {
                            return (node_bin, vec![script.to_string_lossy().to_string()]);
                        }
                        None => {}
                    }
                    ("cmd.exe".to_string(), vec!["/C".to_string(), resolved_str])
                }
                "ps1" => (
                    "powershell.exe".to_string(),
                    vec![
                        "-NoProfile".to_string(),
                        "-ExecutionPolicy".to_string(),
                        "Bypass".to_string(),
                        "-File".to_string(),
                        resolved_str,
                    ],
                ),
                _ => (resolved_str, Vec::new()),
            };
        }
    }

    #[cfg(unix)]
    {
        // Las apps lanzadas desde entornos gráficos en Linux y macOS suelen omitir rutas
        // de usuario (`~/.local/bin`, `~/.cargo/bin`) y Homebrew (`/opt/homebrew/bin`).
        if let Some(resolved) = find_unix_cli_path(exe_name) {
            return (resolved.to_string_lossy().to_string(), Vec::new());
        }
    }

    (exe_name.to_string(), Vec::new())
}

/// Devuelve la ruta completa solo cuando `exe_name` no está en `PATH` pero existe
/// en las carpetas binarias del usuario (`~/.local/bin`, `~/.cargo/bin`, `~/.npm-global/bin`).
#[cfg(any(unix, test))]
pub(super) fn find_unix_cli_in(
    exe_name: &str,
    path_var: Option<&std::ffi::OsStr>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    if exe_name.is_empty() || exe_name.contains('/') {
        return None;
    }
    if let Some(path_var) = path_var
        && std::env::split_paths(path_var).any(|dir| dir.join(exe_name).is_file())
    {
        return None;
    }
    let home = home?;
    [
        home.join(".local").join("bin"),
        home.join(".cargo").join("bin"),
        home.join(".npm-global").join("bin"),
        home.join(".volta").join("bin"),
    ]
    .into_iter()
    .map(|dir| dir.join(exe_name))
    .find(|candidate| candidate.is_file())
}

#[cfg(unix)]
fn is_unix_cli_installed(exe_name: &str) -> bool {
    if cfg!(test) {
        let in_path = std::env::var_os("PATH")
            .is_some_and(|pv| std::env::split_paths(&pv).any(|d| d.join(exe_name).is_file()));
        return in_path || find_unix_cli_path(exe_name).is_some();
    }
    static CACHE: OnceLock<RwLock<HashMap<(String, u64), (Instant, bool)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (exe_name.to_string(), cli_env_cache_key(None));
    if let Ok(guard) = cache.read()
        && let Some((ts, found)) = guard.get(&key)
        && ts.elapsed() < if *found { CLI_CACHE_TTL } else { CLI_NEG_CACHE_TTL }
    {
        return *found;
    }
    let in_path = std::env::var_os("PATH")
        .is_some_and(|pv| std::env::split_paths(&pv).any(|d| d.join(exe_name).is_file()));
    let found = in_path || find_unix_cli_path(exe_name).is_some();
    if let Ok(mut guard) = cache.write() {
        if guard.len() >= CLI_CACHE_MAX_ENTRIES {
            guard.retain(|_, (ts, ok)| {
                ts.elapsed() < if *ok { CLI_CACHE_TTL } else { CLI_NEG_CACHE_TTL }
            });
            if guard.len() >= CLI_CACHE_MAX_ENTRIES {
                guard.clear();
            }
        }
        guard.insert(key, (Instant::now(), found));
    }
    found
}

#[cfg(unix)]
pub(crate) fn find_unix_cli_path(exe_name: &str) -> Option<PathBuf> {
    if cfg!(test) {
        return find_unix_cli_path_uncached(exe_name);
    }
    static CACHE: OnceLock<RwLock<HashMap<(String, u64), (Instant, Option<PathBuf>)>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (exe_name.to_string(), cli_env_cache_key(None));
    if let Ok(guard) = cache.read()
        && let Some((ts, cached)) = guard.get(&key)
        && ts.elapsed() < if cached.is_some() { CLI_CACHE_TTL } else { CLI_NEG_CACHE_TTL }
    {
        return cached.clone();
    }
    let fresh = find_unix_cli_path_uncached(exe_name);
    if let Ok(mut guard) = cache.write() {
        if guard.len() >= CLI_CACHE_MAX_ENTRIES {
            guard.retain(|_, (ts, val)| {
                ts.elapsed() < if val.is_some() { CLI_CACHE_TTL } else { CLI_NEG_CACHE_TTL }
            });
            if guard.len() >= CLI_CACHE_MAX_ENTRIES {
                guard.clear();
            }
        }
        guard.insert(key, (Instant::now(), fresh.clone()));
    }
    fresh
}

#[cfg(unix)]
fn find_unix_cli_path_uncached(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(found) = find_unix_cli_in(exe_name, path_var.as_deref(), home.as_deref()) {
        return Some(found);
    }
    if exe_name.is_empty() || exe_name.contains('/') {
        return None;
    }
    if let Some(ref pv) = path_var
        && std::env::split_paths(pv).any(|dir| dir.join(exe_name).is_file())
    {
        return None;
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let candidate = Path::new(dir).join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// En Unix (macOS `.app` / Linux GUI con `PATH` mínimo) y Windows (CLIs o Node.js recién
/// instalados en la misma sesión vía onboarding 1-clic), añade rutas estándar de usuario y
/// el directorio del binario resuelto para que los subprocesos encuentren `node` y herramientas vecinas.
pub(crate) fn augment_child_path(
    base_path: Option<&std::ffi::OsStr>,
    program: &str,
) -> Option<std::ffi::OsString> {
    if cfg!(test) {
        return augment_child_path_uncached(base_path, program);
    }
    static CACHE: OnceLock<RwLock<HashMap<(String, u64), (Instant, Option<std::ffi::OsString>)>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (program.to_string(), cli_env_cache_key(base_path));
    if let Ok(guard) = cache.read()
        && let Some((ts, cached)) = guard.get(&key)
        && ts.elapsed() < CLI_CACHE_TTL
    {
        return cached.clone();
    }
    let fresh = augment_child_path_uncached(base_path, program);
    if let Ok(mut guard) = cache.write() {
        if guard.len() >= CLI_CACHE_MAX_ENTRIES {
            guard.retain(|_, (ts, _)| ts.elapsed() < CLI_CACHE_TTL);
            if guard.len() >= CLI_CACHE_MAX_ENTRIES {
                guard.clear();
            }
        }
        guard.insert(key, (Instant::now(), fresh.clone()));
    }
    fresh
}

fn augment_child_path_uncached(
    base_path: Option<&std::ffi::OsStr>,
    program: &str,
) -> Option<std::ffi::OsString> {
    #[cfg(unix)]
    {
        let mut dirs: Vec<PathBuf> = base_path
            .map(std::env::split_paths)
            .map(|it| it.collect())
            .unwrap_or_default();
        let mut extras: Vec<PathBuf> = Vec::new();
        if let Some(parent) = Path::new(program).parent()
            && !parent.as_os_str().is_empty()
            && parent.is_dir()
        {
            extras.push(parent.to_path_buf());
        }
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for rel in [".local/bin", ".cargo/bin", ".npm-global/bin", ".volta/bin"] {
                let d = home.join(rel);
                if d.is_dir() {
                    extras.push(d);
                }
            }
        }
        for sys in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let d = PathBuf::from(sys);
            if d.is_dir() {
                extras.push(d);
            }
        }
        for dir in extras {
            if !dirs.iter().any(|existing| existing == &dir) {
                dirs.push(dir);
            }
        }
        std::env::join_paths(dirs).ok().or_else(|| base_path.map(ToOwned::to_owned))
    }
    #[cfg(target_os = "windows")]
    {
        let mut dirs: Vec<PathBuf> = base_path
            .map(std::env::split_paths)
            .map(|it| it.collect())
            .unwrap_or_default();
        let mut extras: Vec<PathBuf> = Vec::new();
        if let Some(parent) = Path::new(program).parent()
            && !parent.as_os_str().is_empty()
            && parent.is_dir()
        {
            extras.push(parent.to_path_buf());
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            let d = PathBuf::from(appdata).join("npm");
            if d.is_dir() {
                extras.push(d);
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            for d in [
                PathBuf::from(&local).join("agy").join("bin"),
                PathBuf::from(&local).join("Programs").join("nodejs"),
            ] {
                if d.is_dir() {
                    extras.push(d);
                }
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let d = PathBuf::from(home).join(".local").join("bin");
            if d.is_dir() {
                extras.push(d);
            }
        }
        if let Ok(pf) = std::env::var("ProgramFiles") {
            let d = PathBuf::from(pf).join("nodejs");
            if d.is_dir() {
                extras.push(d);
            }
        }
        let default_node = PathBuf::from(r"C:\Program Files\nodejs");
        if default_node.is_dir() {
            extras.push(default_node);
        }
        for dir in extras {
            let norm = dir.to_string_lossy().to_ascii_lowercase();
            if !dirs
                .iter()
                .any(|existing| existing.to_string_lossy().to_ascii_lowercase() == norm)
            {
                dirs.push(dir);
            }
        }
        std::env::join_paths(dirs).ok().or_else(|| base_path.map(ToOwned::to_owned))
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = program;
        base_path.map(ToOwned::to_owned)
    }
}

#[cfg(target_os = "windows")]
fn find_windows_cli_path(exe_name: &str) -> Option<PathBuf> {
    if cfg!(test) {
        return find_windows_cli_path_uncached(exe_name);
    }
    static CACHE: OnceLock<RwLock<HashMap<(String, u64), (Instant, Option<PathBuf>)>>> =
        OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    let key = (exe_name.to_ascii_lowercase(), cli_env_cache_key(None));
    if let Ok(guard) = cache.read()
        && let Some((ts, cached)) = guard.get(&key)
        && ts.elapsed() < if cached.is_some() { CLI_CACHE_TTL } else { CLI_NEG_CACHE_TTL }
    {
        return cached.clone();
    }
    let fresh = find_windows_cli_path_uncached(exe_name);
    if let Ok(mut guard) = cache.write() {
        if guard.len() >= CLI_CACHE_MAX_ENTRIES {
            guard.retain(|_, (ts, val)| {
                ts.elapsed() < if val.is_some() { CLI_CACHE_TTL } else { CLI_NEG_CACHE_TTL }
            });
            if guard.len() >= CLI_CACHE_MAX_ENTRIES {
                guard.clear();
            }
        }
        guard.insert(key, (Instant::now(), fresh.clone()));
    }
    fresh
}

#[cfg(target_os = "windows")]
fn find_windows_cli_path_uncached(exe_name: &str) -> Option<PathBuf> {
    let mut search_dirs = Vec::<PathBuf>::new();
    if exe_name.eq_ignore_ascii_case("opencode")
        && let Ok(appdata) = std::env::var("APPDATA")
    {
        search_dirs.push(
            Path::new(&appdata)
                .join("npm")
                .join("node_modules")
                .join("opencode-ai")
                .join("bin"),
        );
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        search_dirs.extend(std::env::split_paths(&path_var));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        search_dirs.push(Path::new(&appdata).join("npm"));
    }
    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        search_dirs.push(Path::new(&local_appdata).join("agy").join("bin"));
        search_dirs.push(Path::new(&local_appdata).join("Programs").join("nodejs"));
    }
    if let Ok(userprofile) = std::env::var("USERPROFILE") {
        search_dirs.push(Path::new(&userprofile).join(".local").join("bin"));
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        search_dirs.push(Path::new(&program_files).join("nodejs"));
    }
    search_dirs.push(PathBuf::from(r"C:\Program Files\nodejs"));

    let extensions = ["exe", "cmd", "bat", "ps1"];
    for dir in search_dirs {
        for ext in extensions {
            let candidate = dir.join(format!("{exe_name}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
