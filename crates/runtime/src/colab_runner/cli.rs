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

mod invocation;
mod output;
mod tunnel;
mod usage;

pub use invocation::{
    build_colab_invocation,
    looks_like_windows_binary,
    resolve_effective_colab_bin,
    resolve_windows_colab_bin_in,
    sh_quote,
    validate_local_endpoint,
    windows_path_to_wsl,
    wsl_path_to_windows,
};
use invocation::resolve_current_colab_invocation;
pub use output::{
    diagnose_colab_error,
    parse_colab_exec_output,
    strip_xssi_and_ansi,
    validate_remote_colab_path,
};
pub use tunnel::{build_colab_proxy_ssh_tunnel_command, build_ssh_tunnel_command};
pub use usage::{
    extract_session_id,
    merge_ccu_capabilities_from_text,
    parse_colab_sessions,
    parse_colab_usage,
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
