//! Ejecutor multiplataforma de `google-colab-cli` (`colab`), parsers puros y guardias loopback.
//!
//! - Linux / macOS: usa `COLAB_BIN` si está definido, `~/.local/bin/colab`, `/opt/homebrew/bin/colab` o `colab` en `PATH`.
//! - Windows: usa `COLAB_BIN` si está definido, auto-detecta `%USERPROFILE%\.local\bin\colab.exe` / `PATH`,
//!   o encapsula vía `wsl.exe -- bash -lc ...` con conversión `C:\... <-> /mnt/c/...` y siempre `CREATE_NO_WINDOW` (`0x0800_0000`).

use std::ffi::OsStr;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::types::{
    ColabErrorDiagnostic, ColabErrorKind, ColabExecResult, ColabGpu, ColabSessionInfo,
    ColabUsageSnapshot,
};

const DEFAULT_COLAB_CLI_TIMEOUT_SECS: u64 = 90;
const PROBE_COLAB_CLI_TIMEOUT_SECS: u64 = 6;

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Plataforma objetivo usada para generar comandos (permite tests deterministas en cualquier SO).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostPlatform {
    Windows,
    Unix,
}

impl HostPlatform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Plan concreto de ejecución de un comando `colab` (program + args).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColabCliInvocation {
    pub program: String,
    pub args: Vec<String>,
    pub mode: String,
}

/// Escapa un argumento para shell POSIX (`bash -lc`) usando comillas simples seguras.
pub fn sh_quote(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_string();
    }
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | ':' | '=' | '@' | ','))
    {
        return arg.to_string();
    }
    format!("'{}'", arg.replace('\'', "'\"'\"'"))
}

/// Convierte una ruta de Windows (`C:\Users\alice\a.png`) al formato WSL2 (`/mnt/c/Users/alice/a.png`).
/// Deja intactas las rutas POSIX o URLs.
pub fn windows_path_to_wsl(raw: &str) -> String {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = trimmed[3..].replace('\\', "/");
        return format!("/mnt/{drive}/{rest}");
    }
    trimmed.to_string()
}

/// Convierte una ruta WSL2 (`/mnt/c/Users/...`) a ruta de Windows (`C:\Users\...`).
pub fn wsl_path_to_windows(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("/mnt/") {
        let mut chars = rest.chars();
        if let Some(drive) = chars.next()
            && drive.is_ascii_alphabetic()
        {
            let tail = chars.as_str();
            if tail.is_empty() {
                return format!("{}:\\", drive.to_ascii_uppercase());
            }
            if let Some(after_slash) = tail.strip_prefix('/') {
                return format!(
                    "{}:\\{}",
                    drive.to_ascii_uppercase(),
                    after_slash.replace('/', "\\")
                );
            }
        }
    }
    trimmed.to_string()
}

/// Valida estrictamente que un endpoint de túnel Colab sea loopback local (`http://127.0.0.1:...` o `http://localhost:...`)
/// y bloquea explícitamente túneles públicos (`ngrok`, `cloudflared`, `trycloudflare`, `0.0.0.0`).
pub fn validate_local_endpoint(url: &str) -> Result<String, String> {
    let clean = url.trim().trim_end_matches('/');
    let low = clean.to_ascii_lowercase();
    for forbidden in ["ngrok", "cloudflared", "trycloudflare", "loca.lt", "serveo", "0.0.0.0"] {
        if low.contains(forbidden) {
            return Err(format!(
                "Túnel público/no-loopback prohibido por seguridad ToS ({forbidden}): usa solo 127.0.0.1."
            ));
        }
    }
    if !crate::provider_api::is_loopback_http_url(clean) {
        return Err(format!(
            "Endpoint Colab inválido (`{clean}`): solo se permite loopback local http://127.0.0.1:<puerto>."
        ));
    }
    Ok(clean.to_string())
}

/// Construye el plan de invocación de `colab` para Unix o Windows (WSL2 / `COLAB_BIN`).
pub fn build_colab_invocation(
    colab_args: &[String],
    platform: HostPlatform,
    colab_bin_env: Option<&str>,
    wsl_distro: Option<&str>,
) -> ColabCliInvocation {
    let env_bin = colab_bin_env.map(str::trim).filter(|s| !s.is_empty());

    match platform {
        HostPlatform::Unix => {
            if let Some(bin) = env_bin {
                return ColabCliInvocation {
                    program: bin.to_string(),
                    args: colab_args.to_vec(),
                    mode: "custom".into(),
                };
            }
            let resolved = resolve_unix_colab_bin().unwrap_or_else(|| "colab".into());
            ColabCliInvocation {
                program: resolved,
                args: colab_args.to_vec(),
                mode: "native".into(),
            }
        }
        HostPlatform::Windows => {
            if let Some(bin) = env_bin {
                // Si `COLAB_BIN` apunta a un binario Windows (.exe/.cmd/ruta con `:\`) ejecutar directo.
                let looks_win = bin.ends_with(".exe")
                    || bin.ends_with(".cmd")
                    || bin.ends_with(".bat")
                    || (bin.len() >= 3 && bin.as_bytes()[1] == b':');
                if looks_win {
                    return ColabCliInvocation {
                        program: bin.to_string(),
                        args: colab_args.to_vec(),
                        mode: "custom".into(),
                    };
                }
                // Si `COLAB_BIN` es una ruta POSIX (dentro de WSL2), envolver en wsl.exe.
                return build_wsl_invocation(bin, colab_args, wsl_distro, "wsl2-custom");
            }
            build_wsl_invocation(
                "$(command -v colab || echo \"$HOME/.local/bin/colab\")",
                colab_args,
                wsl_distro,
                "wsl2",
            )
        }
    }
}

fn build_wsl_invocation(
    bin_expr: &str,
    colab_args: &[String],
    wsl_distro: Option<&str>,
    mode: &str,
) -> ColabCliInvocation {
    let quoted_args: Vec<String> = colab_args
        .iter()
        .map(|a| sh_quote(&windows_path_to_wsl(a)))
        .collect();
    let bin_part = if bin_expr.starts_with("$(") {
        bin_expr.to_string()
    } else {
        sh_quote(bin_expr)
    };
    let script = format!(
        "export PATH=\"$HOME/.local/bin:$PATH\"; {bin_part} {}",
        quoted_args.join(" ")
    );
    let mut args = Vec::new();
    if let Some(distro) = wsl_distro.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-d".into());
        args.push(distro.to_string());
    }
    args.push("--".into());
    args.push("bash".into());
    args.push("-lc".into());
    args.push(script);
    ColabCliInvocation {
        program: "wsl.exe".into(),
        args,
        mode: mode.into(),
    }
}

/// Determina si una ruta de binario apunta a un ejecutable nativo de Windows.
pub fn looks_like_windows_binary(bin: &str) -> bool {
    let low = bin.trim().to_ascii_lowercase();
    low.ends_with(".exe")
        || low.ends_with(".cmd")
        || low.ends_with(".bat")
        || (bin.len() >= 3 && bin.as_bytes()[1] == b':')
}

/// Busca `colab.exe` / `colab.cmd` nativo en Windows dentro de `home` y `PATH` (función pura para tests).
pub fn resolve_windows_colab_bin_in(home: Option<&Path>, path_env: Option<&OsStr>) -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(h) = home {
        candidates.push(h.join(".local").join("bin").join("colab.exe"));
        candidates.push(h.join(".local").join("bin").join("colab.cmd"));
        candidates.push(h.join(".cargo").join("bin").join("colab.exe"));
    }
    if let Some(paths) = path_env {
        for dir in std::env::split_paths(paths) {
            if !dir.as_os_str().is_empty() {
                candidates.push(dir.join("colab.exe"));
                candidates.push(dir.join("colab.cmd"));
            }
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c.to_string_lossy().into_owned());
        }
    }
    None
}

fn resolve_windows_colab_bin() -> Option<String> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let path_env = std::env::var_os("PATH");
    resolve_windows_colab_bin_in(home.as_deref(), path_env.as_deref())
}

fn resolve_unix_colab_bin() -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(Path::new(&home).join(".local/bin/colab"));
        candidates.push(Path::new(&home).join(".cargo/bin/colab"));
    }
    candidates.push(Path::new("/opt/homebrew/bin/colab").to_path_buf());
    candidates.push(Path::new("/usr/local/bin/colab").to_path_buf());
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if !dir.as_os_str().is_empty() {
                candidates.push(dir.join("colab"));
            }
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c.to_string_lossy().into_owned());
        }
    }
    None
}

/// Resuelve el binario efectivo de `colab` para el host actual (`COLAB_BIN` -> binario nativo -> None para WSL2).
pub fn resolve_effective_colab_bin(platform: HostPlatform) -> Option<String> {
    if let Ok(env_bin) = std::env::var("COLAB_BIN") {
        let trimmed = env_bin.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    match platform {
        HostPlatform::Unix => resolve_unix_colab_bin(),
        HostPlatform::Windows => {
            // Si el usuario forzó una distro WSL2 explícita, respetar WSL2 salvo `COLAB_BIN`.
            let forced_wsl = std::env::var("COCKPIT_COLAB_WSL_DISTRO")
                .ok()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            if forced_wsl {
                None
            } else {
                resolve_windows_colab_bin()
            }
        }
    }
}

fn resolve_current_colab_invocation(colab_args: &[String]) -> ColabCliInvocation {
    let platform = HostPlatform::current();
    let explicit_env = std::env::var("COLAB_BIN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let wsl_distro = std::env::var("COCKPIT_COLAB_WSL_DISTRO").ok();

    if explicit_env.is_some() {
        return build_colab_invocation(
            colab_args,
            platform,
            explicit_env.as_deref(),
            wsl_distro.as_deref(),
        );
    }

    if platform == HostPlatform::Windows
        && wsl_distro.as_deref().map(str::trim).unwrap_or("").is_empty()
        && let Some(native_win) = resolve_windows_colab_bin()
    {
        return ColabCliInvocation {
            program: native_win,
            args: colab_args.to_vec(),
            mode: "native".into(),
        };
    }

    build_colab_invocation(colab_args, platform, None, wsl_distro.as_deref())
}

/// Construye un `std::process::Command` oculto (0 ventanas cmd en Windows) para cualquier binario.
pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Instrucciones de instalación claras según el sistema operativo actual.
pub fn cli_install_hint_for(platform: HostPlatform) -> String {
    match platform {
        HostPlatform::Windows => {
            "Windows: `uv tool install google-colab-cli && colab usage` (abre login Google OAuth2 en navegador; también soporta `COLAB_BIN` o WSL2).".into()
        }
        HostPlatform::Unix => {
            "macOS / Linux: `uv tool install google-colab-cli && colab usage` (o `pip install google-colab-cli`).".into()
        }
    }
}

/// Elimina el prefijo anti-XSSI de Google (`)]}'`) y secuencias ANSI para parsear JSON/tablas con fiabilidad.
pub fn strip_xssi_and_ansi(raw: &str) -> String {
    let mut ansi = orchestrator_core::AnsiParser::new();
    let clean: String = ansi.parse_chunk(raw).into_iter().map(|s| s.text).collect();
    let trimmed = clean.trim();
    for prefix in [")]}'\r\n", ")]}'\n", ")]}',\n", ")]}'"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Clasifica un error de Google Colab CLI / OAuth / REST / Kernel con un diagnóstico accionable.
pub fn diagnose_colab_error(detail: &str) -> ColabErrorDiagnostic {
    let clean = strip_xssi_and_ansi(detail);
    let low = clean.to_ascii_lowercase();
    let (kind, remediation) = if low.contains("no such file or directory")
        || low.contains("program not found")
        || low.contains("command not found")
        || low.contains("not recognized as an internal or external command")
        || low.contains("os error 2")
        || low.contains("os error 3")
        || low.contains("the system cannot find the file specified")
        || low.contains("the system cannot find the path specified")
        || low.contains("el sistema no puede encontrar el archivo especificado")
        || low.contains("el sistema no puede encontrar la ruta especificada")
    {
        (
            ColabErrorKind::CliMissing,
            cli_install_hint_for(HostPlatform::current()),
        )
    } else if low.contains("timeout tras ")
        || low.contains("timed out")
        || (low.contains("timeout")
            && !low.contains("401")
            && !low.contains("403")
            && !low.contains("unauthorized")
            && !low.contains("invalid_grant"))
    {
        (
            ColabErrorKind::Timeout,
            "Colab CLI or kernel execution timed out. For long GPU jobs, launch in background (`nohup ... > /content/job.log 2>&1 &`) and poll briefly instead of blocking `run`, or increase `timeout_secs`.".into(),
        )
    } else if low.contains("401")
        || low.contains("403")
        || low.contains("unauthorized")
        || low.contains("unauthenticated")
        || low.contains("invalid_grant")
        || low.contains("token expired")
        || low.contains("token has been expired")
        || low.contains("refresherror")
        || low.contains("not logged in")
        || low.contains("login required")
        || low.contains("credentials")
        || low.contains("oauth")
    {
        (
            ColabErrorKind::AuthRequired,
            "Google Colab OAuth token is missing or expired. Do NOT retry `cockpit_colab(action: \"run\")` in a loop; ask the user to run `colab usage` (or `colab auth login`) in a terminal to complete Google OAuth2 login in their browser, then retry.".into(),
        )
    } else if low.contains("503")
        || low.contains("unavailable")
        || low.contains("no capacity")
        || low.contains("cannot connect to gpu backend")
        || low.contains("gpu backend")
    {
        (
            ColabErrorKind::CapacityUnavailable,
            "Requested Colab GPU capacity is temporarily unavailable (HTTP 503). Retry with `gpu: \"auto\"` or `gpu: \"t4\"`.".into(),
        )
    } else if low.contains("429")
        || low.contains("quota")
        || low.contains("usage limit")
        || low.contains("compute units")
        || low.contains("insufficient balance")
    {
        (
            ColabErrorKind::QuotaExhausted,
            "Google Colab compute quota/usage limit reached. Check `/colab status` or stop idle runtimes before retrying.".into(),
        )
    } else if low.contains("session not found")
        || low.contains("no such session")
        || low.contains("unknown session")
        || low.contains("no active session")
        || low.contains("runtime disconnected")
    {
        (
            ColabErrorKind::SessionNotFound,
            "Colab session is missing or disconnected. Call `cockpit_colab(action: \"connect\")` or pass `ephemeral: true` on `run`.".into(),
        )
    } else if low.contains("connection refused")
        || low.contains("connection reset")
        || low.contains("websocket")
        || low.contains("ssl")
        || low.contains("proxy")
        || low.contains("dns")
        || low.contains("name or service not known")
    {
        (
            ColabErrorKind::NetworkOrProxy,
            "Network/WebSocket/proxy failure reaching Google Colab. Check internet/VPN/proxy settings and retry.".into(),
        )
    } else if low.contains("traceback (most recent call last)")
        || low.contains("syntaxerror")
        || low.contains("modulenotfounderror")
        || low.contains("runtimeerror")
        || low.contains("valueerror")
        || low.contains("cuda out of memory")
    {
        (
            ColabErrorKind::KernelError,
            "Remote Python kernel raised an exception. Inspect `kernel_error`/`stderr` and fix the script or install missing packages in `/content`.".into(),
        )
    } else {
        (
            ColabErrorKind::Unknown,
            "Run `cockpit_colab(action: \"status\")` to verify CLI installation, OAuth session, and active runtimes.".into(),
        )
    };
    ColabErrorDiagnostic {
        kind,
        message: clean.chars().take(600).collect(),
        remediation,
    }
}

/// Valida y normaliza una ruta remota dentro de la VM de Google Colab (por defecto bajo `/content/`).
pub fn validate_remote_colab_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("La ruta remota de Colab no puede estar vacía.".into());
    }
    if trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err("La ruta remota contiene caracteres de control inválidos.".into());
    }
    let slashed = trimmed.replace('\\', "/");
    if slashed.split('/').any(|seg| seg == "..") {
        return Err("La ruta remota de Colab no puede contener traversal (`..`).".into());
    }
    if slashed.starts_with('/') {
        Ok(slashed)
    } else {
        Ok(format!("/content/{}", slashed.trim_start_matches("./")))
    }
}

/// Parsea la salida de `colab exec` (soporta sobres JSON de kernel Jupyter o stdout/stderr plano).
pub fn parse_colab_exec_output(
    session_id: &str,
    ephemeral: bool,
    stdout_raw: &str,
    stderr_raw: &str,
    elapsed_ms: u64,
) -> ColabExecResult {
    let clean_out = strip_xssi_and_ansi(stdout_raw);
    let clean_err = strip_xssi_and_ansi(stderr_raw);

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&clean_out)
        && val.is_object()
    {
        let status_str = val.get("status").and_then(|v| v.as_str()).unwrap_or("ok");
        let mut out_parts: Vec<String> = Vec::new();
        let mut err_parts: Vec<String> = Vec::new();
        if let Some(s) = val.get("stdout").and_then(|v| v.as_str())
            && !s.trim().is_empty()
        {
            out_parts.push(s.to_string());
        }
        if let Some(s) = val.get("stderr").and_then(|v| v.as_str())
            && !s.trim().is_empty()
        {
            err_parts.push(s.to_string());
        }
        if let Some(outputs) = val.get("outputs").and_then(|v| v.as_array()) {
            for item in outputs {
                let kind = item.get("output_type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "stream" {
                    let text = item
                        .get("text")
                        .map(|t| {
                            t.as_str().map(str::to_string).unwrap_or_else(|| {
                                t.as_array()
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|x| x.as_str())
                                            .collect::<Vec<_>>()
                                            .join("")
                                    })
                                    .unwrap_or_default()
                            })
                        })
                        .unwrap_or_default();
                    if !text.is_empty() {
                        if item.get("name").and_then(|v| v.as_str()) == Some("stderr") {
                            err_parts.push(text);
                        } else {
                            out_parts.push(text);
                        }
                    }
                } else if kind == "execute_result" || kind == "display_data" {
                    if let Some(plain) = item
                        .get("data")
                        .and_then(|d| d.get("text/plain"))
                        .and_then(|v| v.as_str())
                    {
                        out_parts.push(plain.to_string());
                    }
                } else if kind == "error" {
                    let ename = item.get("ename").and_then(|v| v.as_str()).unwrap_or("Error");
                    let evalue = item.get("evalue").and_then(|v| v.as_str()).unwrap_or("");
                    err_parts.push(format!("{ename}: {evalue}"));
                }
            }
        }
        let mut kernel_error = None;
        if status_str.eq_ignore_ascii_case("error") || val.get("ename").is_some() {
            let ename = val.get("ename").and_then(|v| v.as_str()).unwrap_or("KernelError");
            let evalue = val.get("evalue").and_then(|v| v.as_str()).unwrap_or("");
            let tb = val
                .get("traceback")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .filter(|s| !s.trim().is_empty());
            kernel_error = Some(match tb {
                Some(t) => format!("{ename}: {evalue}\n{}", strip_xssi_and_ansi(&t)),
                None => format!("{ename}: {evalue}"),
            });
        }
        if !clean_err.is_empty() {
            err_parts.push(clean_err);
        }
        let ok = kernel_error.is_none() && !status_str.eq_ignore_ascii_case("error");
        return ColabExecResult {
            ok,
            session_id: session_id.to_string(),
            ephemeral,
            stdout: out_parts.join("\n").trim().to_string(),
            stderr: err_parts.join("\n").trim().to_string(),
            kernel_error,
            elapsed_ms,
        };
    }

    // Plain stdout/stderr: filter out `[colab]` transport log lines while preserving real output.
    let filtered_out: String = clean_out
        .lines()
        .filter(|l| !l.trim_start().starts_with("[colab]"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let kernel_error = if clean_err.contains("Traceback (most recent call last)")
        || filtered_out.contains("Traceback (most recent call last)")
    {
        Some(if !clean_err.is_empty() {
            clean_err.clone()
        } else {
            filtered_out.clone()
        })
    } else {
        None
    };
    ColabExecResult {
        ok: kernel_error.is_none(),
        session_id: session_id.to_string(),
        ephemeral,
        stdout: filtered_out,
        stderr: clean_err,
        kernel_error,
        elapsed_ms,
    }
}

fn run_command_with_timeout(
    mut cmd: Command,
    timeout_secs: u64,
) -> Result<(Option<i32>, String, String), String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).trim().to_string()
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stderr_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).trim().to_string()
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Ok(st.code()),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(format!(
                        "Timeout tras {timeout_secs}s ejecutando `colab`."
                    ));
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => break Err(e.to_string()),
        }
    };
    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    match status {
        Ok(code) => Ok((code, stdout, stderr)),
        Err(timeout_err) => Err(if stderr.is_empty() {
            timeout_err
        } else {
            format!("{timeout_err} | stderr: {}", stderr.chars().take(240).collect::<String>())
        }),
    }
}

/// Comprueba si `google-colab-cli` (`colab`) está disponible en el entorno actual sin bloquear ventanas.
pub fn probe_cli_availability() -> (bool, String) {
    for flag in ["--version", "version"] {
        let inv = resolve_current_colab_invocation(&[flag.into()]);
        let mut cmd = hidden_command(&inv.program);
        cmd.args(&inv.args);
        if let Ok((Some(0), _, _)) = run_command_with_timeout(cmd, PROBE_COLAB_CLI_TIMEOUT_SECS) {
            return (true, inv.mode);
        }
    }
    (false, "missing".into())
}

/// Ejecuta `colab <args...>` con timeout explícito y devuelve `(stdout, stderr)` por separado.
pub fn run_colab_cli_full_with_timeout(
    colab_args: &[String],
    timeout_secs: u64,
) -> Result<(String, String), String> {
    let inv = resolve_current_colab_invocation(colab_args);
    let mut cmd = hidden_command(&inv.program);
    cmd.args(&inv.args);
    let (code, stdout, stderr) = run_command_with_timeout(cmd, timeout_secs).map_err(|e| {
        let diag = diagnose_colab_error(&e);
        if diag.kind == ColabErrorKind::CliMissing {
            format!(
                "No se pudo ejecutar `{}` ({}): {}. {}",
                inv.program, inv.mode, diag.message, diag.remediation
            )
        } else {
            format!(
                "`colab {}` falló [{:?}] ({}): {}. {}",
                colab_args.join(" "),
                diag.kind,
                inv.mode,
                diag.message,
                diag.remediation
            )
        }
    })?;
    if code != Some(0) {
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("código de salida {code:?}")
        };
        let diag = diagnose_colab_error(&detail);
        return Err(format!(
            "`colab {}` falló [{:?}]: {} ({})",
            colab_args.join(" "),
            diag.kind,
            diag.message,
            diag.remediation
        ));
    }
    Ok((stdout, stderr))
}

/// Ejecuta `colab <args...>` y devuelve `(stdout, stderr)` por separado.
pub fn run_colab_cli_full(colab_args: &[String]) -> Result<(String, String), String> {
    run_colab_cli_full_with_timeout(colab_args, DEFAULT_COLAB_CLI_TIMEOUT_SECS)
}

/// Ejecuta `colab <args...>` y devuelve `stdout` combinado (o error limpio con `stderr`).
pub fn run_colab_cli(colab_args: &[String]) -> Result<String, String> {
    let (stdout, stderr) = run_colab_cli_full(colab_args)?;
    Ok(if !stdout.is_empty() { stdout } else { stderr })
}

/// Consulta `colab usage` incluyendo las GPUs/TPUs habilitadas en la cuenta (`eligibleGpus`)
/// mediante `--logtostderr`, con fallback silencioso a `colab usage` estándar salvo fallo de auth/timeout.
pub fn query_colab_usage_with_capabilities() -> Result<ColabUsageSnapshot, String> {
    match run_colab_cli_full_with_timeout(&["--logtostderr".into(), "usage".into()], 30) {
        Ok((stdout, stderr)) => {
            let mut snap = parse_colab_usage(&stdout);
            merge_ccu_capabilities_from_text(&mut snap, &stderr);
            if snap.eligible_gpus.is_empty() {
                merge_ccu_capabilities_from_text(&mut snap, &stdout);
            }
            return Ok(snap);
        }
        Err(err) => {
            let diag = diagnose_colab_error(&err);
            if matches!(
                diag.kind,
                ColabErrorKind::AuthRequired | ColabErrorKind::Timeout | ColabErrorKind::CliMissing
            ) {
                return Err(err);
            }
        }
    }
    let raw = run_colab_cli_full_with_timeout(&["usage".into()], 30).map(|(o, e)| {
        if !o.is_empty() { o } else { e }
    })?;
    Ok(parse_colab_usage(&raw))
}

/// Ejecuta un script Python en una sesión existente vía `colab exec -s <session_id> --timeout 900 -f <tmp.py>`.
pub fn run_colab_exec_script(session_id: &str, python_code: &str) -> Result<String, String> {
    run_colab_exec_script_with_timeout(session_id, python_code, 900)
}

pub(super) fn run_colab_exec_script_with_timeout(
    session_id: &str,
    python_code: &str,
    timeout_secs: u32,
) -> Result<String, String> {
    let (stdout, stderr) = run_colab_exec_script_full(session_id, python_code, timeout_secs)?;
    Ok(if !stdout.is_empty() { stdout } else { stderr })
}

pub(super) fn run_colab_exec_script_full(
    session_id: &str,
    python_code: &str,
    timeout_secs: u32,
) -> Result<(String, String), String> {
    let ts = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0);
    let pid = std::process::id();
    let tmp_path = std::env::temp_dir().join(format!("cockpit_colab_exec_{pid}_{ts}.py"));
    std::fs::write(&tmp_path, python_code)
        .map_err(|e| format!("No se pudo escribir script temporal para `colab exec`: {e}"))?;
    let path_str = tmp_path.to_string_lossy().into_owned();
    let cli_timeout = u64::from(timeout_secs).saturating_add(20);
    let res = run_colab_cli_full_with_timeout(
        &[
            "exec".into(),
            "-s".into(),
            session_id.to_string(),
            "--timeout".into(),
            timeout_secs.to_string(),
            "-f".into(),
            path_str,
        ],
        cli_timeout,
    );
    let _ = std::fs::remove_file(&tmp_path);
    res
}

/// Construye un túnel SSH local estricto usando `colab ssh --proxy-mode -s <session_id>` (compatible con `google-colab-cli >= 0.8`).
/// Soporta `ssh.exe` nativo en Windows cuando `colab_bin` es ejecutable Windows, `ssh` nativo en Unix y fallback WSL2.
pub fn build_colab_proxy_ssh_tunnel_command(
    session_id: &str,
    local_port: u16,
    remote_port: u16,
    colab_bin: Option<&str>,
    identity_file: Option<&str>,
    platform: HostPlatform,
    wsl_distro: Option<&str>,
) -> ColabCliInvocation {
    let forward = format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}");
    let clean_bin = colab_bin.map(str::trim).filter(|s| !s.is_empty());
    let clean_id = identity_file.map(str::trim).filter(|s| !s.is_empty());
    // The proxy authorizes the public key and OpenSSH must sign with the same identity.
    let identity = clean_id.map(|p| format!(" --identity {}", sh_quote(p))).unwrap_or_default();

    match platform {
        HostPlatform::Unix => {
            let bin = clean_bin.unwrap_or("colab");
            let proxy_cmd = format!(
                "{} ssh --proxy-mode -s {}{identity}",
                sh_quote(bin),
                sh_quote(session_id)
            );
            let mut ssh_args = vec![
                "-N".to_string(),
                "-o".into(),
                "ExitOnForwardFailure=yes".into(),
                "-o".into(),
                "ServerAliveInterval=30".into(),
                "-o".into(),
                "ServerAliveCountMax=3".into(),
                "-o".into(),
                "StrictHostKeyChecking=no".into(),
                "-o".into(),
                "UserKnownHostsFile=/dev/null".into(),
                "-o".into(),
                format!("ProxyCommand={proxy_cmd}"),
            ];
            if let Some(id) = clean_id {
                ssh_args.push("-i".into());
                ssh_args.push(id.to_string());
            }
            ssh_args.push("-L".into());
            ssh_args.push(forward);
            ssh_args.push("root@colab".into());
            ColabCliInvocation {
                program: "ssh".into(),
                args: ssh_args,
                mode: "native-ssh".into(),
            }
        }
        HostPlatform::Windows => {
            if let Some(bin) = clean_bin.filter(|b| looks_like_windows_binary(b)) {
                let identity = clean_id.map(|p| format!(" --identity \"{p}\"")).unwrap_or_default();
                let proxy_cmd = format!("\"{bin}\" ssh --proxy-mode -s {session_id}{identity}");
                let mut ssh_args = vec![
                    "-N".to_string(),
                    "-o".into(),
                    "ExitOnForwardFailure=yes".into(),
                    "-o".into(),
                    "ServerAliveInterval=30".into(),
                    "-o".into(),
                    "ServerAliveCountMax=3".into(),
                    "-o".into(),
                    "StrictHostKeyChecking=no".into(),
                    "-o".into(),
                    "UserKnownHostsFile=NUL".into(),
                    "-o".into(),
                    format!("ProxyCommand={proxy_cmd}"),
                ];
                if let Some(id) = clean_id {
                    ssh_args.push("-i".into());
                    ssh_args.push(id.to_string());
                }
                ssh_args.push("-L".into());
                ssh_args.push(forward);
                ssh_args.push("root@colab".into());
                return ColabCliInvocation {
                    program: "ssh.exe".into(),
                    args: ssh_args,
                    mode: "native-ssh".into(),
                };
            }

            let bin_part = clean_bin.map(sh_quote).unwrap_or_else(|| "colab".into());
            let proxy_cmd = format!("{bin_part} ssh --proxy-mode -s {}{identity}", sh_quote(session_id));
            let mut ssh_args = vec![
                "-N".to_string(),
                "-o".into(),
                "ExitOnForwardFailure=yes".into(),
                "-o".into(),
                "ServerAliveInterval=30".into(),
                "-o".into(),
                "ServerAliveCountMax=3".into(),
                "-o".into(),
                "StrictHostKeyChecking=no".into(),
                "-o".into(),
                "UserKnownHostsFile=/dev/null".into(),
                "-o".into(),
                format!("ProxyCommand={proxy_cmd}"),
            ];
            if let Some(id) = clean_id {
                ssh_args.push("-i".into());
                ssh_args.push(id.to_string());
            }
            ssh_args.push("-L".into());
            ssh_args.push(forward);
            ssh_args.push("root@colab".into());
            let quoted: Vec<String> = ssh_args.iter().map(|a| sh_quote(a)).collect();
            let script = format!("export PATH=\"$HOME/.local/bin:$PATH\"; ssh {}", quoted.join(" "));
            let mut args = Vec::new();
            if let Some(distro) = wsl_distro.map(str::trim).filter(|s| !s.is_empty()) {
                args.push("-d".into());
                args.push(distro.to_string());
            }
            args.push("--".into());
            args.push("bash".into());
            args.push("-lc".into());
            args.push(script);
            ColabCliInvocation {
                program: "wsl.exe".into(),
                args,
                mode: "wsl2-ssh".into(),
            }
        }
    }
}

/// Ejecuta un comando POSIX arbitrario (por ej. `ssh -N -L ...` en WSL2 o Unix) sin ventanas visibles.
pub fn build_ssh_tunnel_command(
    ssh_target: &str,
    local_port: u16,
    remote_port: u16,
    identity_file: &str,
    platform: HostPlatform,
    wsl_distro: Option<&str>,
) -> ColabCliInvocation {
    let forward = format!("127.0.0.1:{local_port}:127.0.0.1:{remote_port}");
    let ssh_args = vec![
        "-N".to_string(),
        "-o".into(),
        "ExitOnForwardFailure=yes".into(),
        "-o".into(),
        "ServerAliveInterval=30".into(),
        "-o".into(),
        "ServerAliveCountMax=3".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
        "-i".into(),
        identity_file.to_string(),
        "-L".into(),
        forward,
        ssh_target.to_string(),
    ];
    match platform {
        HostPlatform::Unix => ColabCliInvocation {
            program: "ssh".into(),
            args: ssh_args,
            mode: "native-ssh".into(),
        },
        HostPlatform::Windows => {
            let quoted: Vec<String> = ssh_args.iter().map(|a| sh_quote(a)).collect();
            let script = format!("ssh {}", quoted.join(" "));
            let mut args = Vec::new();
            if let Some(distro) = wsl_distro.map(str::trim).filter(|s| !s.is_empty()) {
                args.push("-d".into());
                args.push(distro.to_string());
            }
            args.push("--".into());
            args.push("bash".into());
            args.push("-lc".into());
            args.push(script);
            ColabCliInvocation {
                program: "wsl.exe".into(),
                args,
                mode: "wsl2-ssh".into(),
            }
        }
    }
}

/// Parsea la salida de `colab sessions` (soporta JSON, prefijo XSSI `)]}'`, ANSI o tabla/texto humano).
pub fn parse_colab_sessions(output: &str) -> Vec<ColabSessionInfo> {
    let cleaned = strip_xssi_and_ansi(output);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let low_all = trimmed.to_ascii_lowercase();
    if low_all.contains("no active sessions") || low_all.contains("no sessions") {
        return Vec::new();
    }

    // 1. Intento JSON (`[ { "id": ..., "gpu": ... } ]` o `{ "sessions": [...] }`).
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let arr = val
            .as_array()
            .or_else(|| val.get("sessions").and_then(|v| v.as_array()));
        if let Some(items) = arr {
            return items
                .iter()
                .filter_map(|item| {
                    let id = item
                        .get("id")
                        .or_else(|| item.get("session_id"))
                        .or_else(|| item.get("name"))
                        .and_then(|v| v.as_str())?
                        .trim()
                        .to_string();
                    if id.is_empty() {
                        return None;
                    }
                    let gpu = item
                        .get("gpu")
                        .or_else(|| item.get("accelerator"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("GPU")
                        .to_string();
                    let status = item
                        .get("status")
                        .or_else(|| item.get("state"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("running")
                        .to_string();
                    let cu_per_hour = item
                        .get("cu_per_hour")
                        .or_else(|| item.get("rate"))
                        .and_then(|v| v.as_f64());
                    let uptime = item
                        .get("uptime")
                        .or_else(|| item.get("duration"))
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    Some(ColabSessionInfo {
                        id,
                        gpu,
                        status,
                        cu_per_hour,
                        uptime,
                        raw_line: item.to_string(),
                    })
                })
                .collect();
        }
    }

    // 2. Fallback tabla / líneas de texto de `colab sessions`.
    let mut sessions = Vec::new();
    for line in trimmed.lines() {
        let clean = line.trim();
        if clean.is_empty()
            || clean.starts_with('-')
            || clean.starts_with('=')
            || clean.starts_with('─')
            || clean.starts_with('┌')
            || clean.starts_with('└')
        {
            continue;
        }
        let low = clean.to_ascii_lowercase();
        if (low.contains("session") && (low.contains("gpu") || low.contains("status")))
            || low.starts_with("id ")
            || low.starts_with("total")
        {
            continue;
        }
        let cols: Vec<&str> = clean
            .split(|c: char| c == '|' || c == '│')
            .flat_map(|seg| seg.split_whitespace())
            .filter(|tok| !tok.is_empty())
            .collect();
        if cols.is_empty() {
            continue;
        }
        // CLI 0.8 reports "[name] endpoint | Hardware: ...". Do not use
        // the brackets, or mistake its [colab] log prefix for a session ID.
        if cols[0] == "[colab]" {
            continue;
        }
        let id = cols[0].trim_end_matches(':').trim_matches(['[', ']']).to_string();
        if id.len() < 2 {
            continue;
        }
        let gpu = cols
            .iter()
            .find(|t| {
                let u = t.to_ascii_uppercase();
                matches!(u.as_str(), "G4" | "A100" | "H100" | "L4" | "T4" | "V100" | "CPU" | "TPU")
                    || u.starts_with("G4")
                    || u.starts_with("A100")
                    || u.starts_with("L4")
                    || u.starts_with("T4")
            })
            .map(|s| (*s).to_string())
            .or_else(|| cols.get(1).map(|s| (*s).to_string()))
            .unwrap_or_else(|| "GPU".into());
        let status = cols
            .iter()
            .find(|t| {
                matches!(
                    t.to_ascii_lowercase().as_str(),
                    "running" | "active" | "ready" | "starting" | "stopping" | "stopped"
                )
            })
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| "running".into());
        let cu_per_hour = extract_rate_per_hour(clean);
        let uptime = cols
            .iter()
            .find(|t| {
                let s = t.to_ascii_lowercase();
                (s.ends_with('m') || s.ends_with('h') || s.ends_with('s'))
                    && s.chars().next().is_some_and(|c| c.is_ascii_digit())
            })
            .map(|s| (*s).to_string());
        sessions.push(ColabSessionInfo {
            id,
            gpu,
            status,
            cu_per_hour,
            uptime,
            raw_line: clean.to_string(),
        });
    }
    sessions
}

/// Parsea la salida de `colab usage` extrayendo `CU/hr`, balance restante, sesiones activas
/// y capacidades GPU/TPU de la cuenta (`eligibleGpus`, `ineligibleGpus`, `eligibleTpus`).
pub fn parse_colab_usage(output: &str) -> ColabUsageSnapshot {
    let cleaned = strip_xssi_and_ansi(output);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return ColabUsageSnapshot::default();
    }

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let mut snap = usage_from_json_value(&val, trimmed);
        if snap.raw.is_empty() {
            snap.raw = trimmed.to_string();
        }
        return snap;
    }

    let cu_per_hour = extract_rate_per_hour(trimmed).unwrap_or(0.0);
    let remaining_cu = extract_remaining_cu(trimmed);
    let active_sessions = extract_active_sessions_count(trimmed)
        .unwrap_or(if cu_per_hour > 0.001 { 1 } else { 0 });

    let mut snap = ColabUsageSnapshot {
        cu_per_hour,
        remaining_cu,
        active_sessions,
        eligible_gpus: Vec::new(),
        ineligible_gpus: Vec::new(),
        eligible_tpus: Vec::new(),
        raw: trimmed.to_string(),
    };
    merge_ccu_capabilities_from_text(&mut snap, trimmed);
    snap
}

fn parse_gpu_array(val: &serde_json::Value, keys: &[&str]) -> Vec<ColabGpu> {
    let mut out = Vec::new();
    for key in keys {
        if let Some(arr) = val.get(*key).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str()
                    && let Some(gpu) = ColabGpu::parse(s)
                    && !out.contains(&gpu)
                {
                    out.push(gpu);
                }
            }
        }
    }
    out
}

fn parse_string_array(val: &serde_json::Value, keys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for key in keys {
        if let Some(arr) = val.get(*key).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty())
                    && !out.iter().any(|x| x == s)
                {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

fn usage_from_json_value(val: &serde_json::Value, raw: &str) -> ColabUsageSnapshot {
    let cu_per_hour = val
        .get("cu_per_hour")
        .or_else(|| val.get("consumptionRateHourly"))
        .or_else(|| val.get("burn_rate"))
        .or_else(|| val.get("rate"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let remaining_cu = val
        .get("remaining_cu")
        .or_else(|| val.get("currentBalance"))
        .or_else(|| val.get("balance"))
        .or_else(|| val.get("compute_units"))
        .and_then(|v| v.as_f64());
    let active_sessions = val
        .get("active_sessions")
        .or_else(|| val.get("assignmentsCount"))
        .or_else(|| val.get("sessions"))
        .and_then(|v| v.as_u64())
        .unwrap_or(if cu_per_hour > 0.001 { 1 } else { 0 }) as usize;
    let eligible_gpus = parse_gpu_array(val, &["eligibleGpus", "eligible_gpus"]);
    let ineligible_gpus = parse_gpu_array(val, &["ineligibleGpus", "ineligible_gpus"]);
    let eligible_tpus = parse_string_array(val, &["eligibleTpus", "eligible_tpus"]);
    ColabUsageSnapshot {
        cu_per_hour,
        remaining_cu,
        active_sessions,
        eligible_gpus,
        ineligible_gpus,
        eligible_tpus,
        raw: raw.to_string(),
    }
}

/// Extrae el payload JSON de `/tun/m/ccu-info` incrustado en logs de `colab --logtostderr usage`
/// (incluso si viene precedido por `)]}'` o dividido en varias líneas).
pub fn merge_ccu_capabilities_from_text(snap: &mut ColabUsageSnapshot, text: &str) {
    let Some(marker) = text
        .find("\"eligibleGpus\"")
        .or_else(|| text.find("\"eligible_gpus\""))
        .or_else(|| text.find("\"ineligibleGpus\""))
    else {
        return;
    };
    let Some(start) = text[..marker].rfind('{') else {
        return;
    };
    let slice = &text[start..];
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut end_idx = None;
    for (i, ch) in slice.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end_idx = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(end) = end_idx else {
        return;
    };
    let json_str = &slice[..end];
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return;
    };
    let parsed = usage_from_json_value(&val, "");
    if !parsed.eligible_gpus.is_empty() {
        snap.eligible_gpus = parsed.eligible_gpus;
    }
    if !parsed.ineligible_gpus.is_empty() {
        snap.ineligible_gpus = parsed.ineligible_gpus;
    }
    if !parsed.eligible_tpus.is_empty() {
        snap.eligible_tpus = parsed.eligible_tpus;
    }
    if snap.remaining_cu.is_none() {
        snap.remaining_cu = parsed.remaining_cu;
    }
    if snap.cu_per_hour <= 0.001 && parsed.cu_per_hour > 0.001 {
        snap.cu_per_hour = parsed.cu_per_hour;
    }
    if snap.active_sessions == 0 && parsed.active_sessions > 0 {
        snap.active_sessions = parsed.active_sessions;
    }
}

fn extract_rate_per_hour(text: &str) -> Option<f64> {
    let low = text.to_ascii_lowercase();
    for needle in ["cu/hr", "cu/h", "/hr", "/h"] {
        if let Some(pos) = low.find(needle) {
            let prefix = text[..pos].trim_end();
            // Toma el último token numérico antes de `cu/hr` o `/hr` (saltando palabra `cu` si existe).
            let mut candidate = prefix.trim_end();
            if candidate.to_ascii_lowercase().ends_with("cu") {
                candidate = candidate[..candidate.len() - 2].trim_end();
            }
            let num_str: String = candidate
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if let Ok(val) = num_str.parse::<f64>() {
                return Some(val);
            }
        }
    }
    None
}

fn extract_remaining_cu(text: &str) -> Option<f64> {
    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("remaining")
            || low.contains("balance")
            || low.contains("available")
            || low.contains("restante")
            || low.contains("compute units")
        {
            if let Some(v) = first_number_after_keyword(line) {
                return Some(v);
            }
        }
    }
    None
}

fn extract_active_sessions_count(text: &str) -> Option<usize> {
    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("active session")
            || low.contains("active assignment")
            || low.contains("sessions:")
            || low.contains("sesiones")
        {
            if let Some(v) = first_number_after_keyword(line) {
                return Some(v.round().max(0.0) as usize);
            }
        }
    }
    None
}

fn first_number_after_keyword(line: &str) -> Option<f64> {
    let after_colon = line.split_once(':').map(|(_, r)| r).unwrap_or(line);
    for token in after_colon.split_whitespace() {
        let clean = token.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
        if !clean.is_empty()
            && clean.chars().any(|c| c.is_ascii_digit())
            && let Ok(v) = clean.parse::<f64>()
        {
            return Some(v);
        }
    }
    None
}

/// Intenta extraer un `session_id` desde la salida de `colab start` / `colab new`.
pub fn extract_session_id(output: &str) -> Option<String> {
    let cleaned = strip_xssi_and_ansi(output);
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(cleaned.trim())
        && let Some(id) = val
            .get("session_id")
            .or_else(|| val.get("sessionId"))
            .or_else(|| val.get("id"))
            .or_else(|| val.get("name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
    {
        return Some(id.trim().to_string());
    }
    for line in cleaned.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("session")
            && let Some((_, rest)) = line.split_once(':').or_else(|| line.split_once('='))
            && let Some(tok) = rest.split_whitespace().next()
        {
            let clean = tok.trim_matches(|c: char| matches!(c, '\'' | '"' | ',' | '.' | '(' | ')' | '[' | ']'));
            if clean.len() >= 3 {
                return Some(clean.to_string());
            }
        }
    }
    // "Session READY." contains no ID. The requested -s name remains authoritative.
    None
}
