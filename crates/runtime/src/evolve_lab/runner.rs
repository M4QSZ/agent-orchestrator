//! Ejecutor seguro de subprocesos con timeout estricto y sandbox Python `uv run --with`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub(super) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(super) const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// Resuelve una ruta relativa contra `root` o la conserva si ya es absoluta.
pub(super) fn resolve_path(root: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

/// Ejecuta un `Command` sin ventana de consola en Windows y con límite estricto de tiempo.
pub(super) fn run_command_with_timeout(
    mut cmd: Command,
    timeout_secs: u64,
    label: &str,
) -> Result<(bool, String, String, String), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Error ejecutando {label}: {e}"))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(5, 600));
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    return Err(format!(
                        "Timeout tras {}s ejecutando {label} (proceso terminado limpiamente).",
                        timeout_secs.clamp(5, 600)
                    ));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = out_handle.join();
                let _ = err_handle.join();
                return Err(format!("Error esperando {label}: {e}"));
            }
        }
    };

    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    Ok((status.success(), status.to_string(), stdout, stderr))
}

/// Ejecuta código Python temporal vía `uv run --with` usando el timeout por defecto (120 s).
pub(super) fn run_uv_python(root: &Path, packages: &[&str], script_code: &str) -> Result<String, String> {
    run_uv_python_with_timeout(root, packages, script_code, DEFAULT_TIMEOUT_SECS)
}

/// Ejecuta un script Python temporal vía `uv run --with` (con fallback a `python`/`python3`) y timeout.
pub(super) fn run_uv_python_with_timeout(
    root: &Path,
    packages: &[&str],
    script_code: &str,
    timeout_secs: u64,
) -> Result<String, String> {
    let tmp_py = std::env::temp_dir().join(format!(
        "cockpit_lab_{}_{}.py",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    fs::write(&tmp_py, script_code)
        .map_err(|e| format!("Error escribiendo script temporal: {e}"))?;

    let mut cmd = if let Some(uv) = crate::bridges::find_uvx_exe()
        .and_then(|p| p.parent().map(|d| d.join(if cfg!(windows) { "uv.exe" } else { "uv" })))
        .filter(|p| p.is_file())
    {
        let mut c = Command::new(uv);
        c.arg("run");
        for pkg in packages {
            let trimmed = pkg.trim();
            if !trimmed.is_empty() {
                c.args(["--with", trimmed]);
            }
        }
        c.args(["python", &tmp_py.to_string_lossy()]);
        c
    } else {
        let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
        c.arg(&tmp_py);
        c
    };
    cmd.current_dir(root);
    if let Some(sf) = super::archive::detect_local_soundfont(root) {
        cmd.env("COCKPIT_SOUNDFONT", sf);
    }

    let res = run_command_with_timeout(cmd, timeout_secs, "laboratorio Python");
    let _ = fs::remove_file(&tmp_py);

    let (ok, status_str, stdout, stderr) = res?;
    if !ok {
        return Err(format!("Exit {status_str}:\n{}\n{}", stdout.trim(), stderr.trim()));
    }
    Ok(stdout)
}
