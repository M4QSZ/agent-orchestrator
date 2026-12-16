//! Sandbox multiplataforma para comandos de hooks (`.cockpit/hooks.json`):
//! - Windows: `CREATE_NO_WINDOW` (`0x0800_0000`) + Win32 Job Object (límites de RAM, procesos y kill-on-close)
//!   + blackhole determinista de proxy (`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`) si `allow_network = false`.
//! - macOS: `sandbox-exec` (Seatbelt) restringiendo escritura al proyecto + `/tmp` y red opcional + PGID kill.
//! - Linux: `bwrap` (Bubblewrap) o `firejail` con raíz solo-lectura, bind del proyecto y `--unshare-net`/`--net=none` + PGID kill.
//! - En todos los SO: purga variables de secretos (`*_API_KEY`, `*_TOKEN`, `AWS_*`) y aplica timeout estricto.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAX_SANDBOX_PIPE_BYTES: usize = 256 * 1024;

/// Escapa de forma segura un argumento antes de interpolarlo en comandos de shell de hooks.
pub(super) fn shell_quote_arg(raw: &str) -> Result<String, String> {
    if raw.contains('\0') {
        return Err("Argumento de hook inválido: contiene byte NUL.".into());
    }
    #[cfg(windows)]
    {
        if raw
            .chars()
            .any(|c| matches!(c, '&' | '|' | '<' | '>' | '^' | '%' | '!' | '\r' | '\n' | '"'))
        {
            return Err(
                "Argumento de hook bloqueado por seguridad: contiene metacaracteres de cmd.exe."
                    .into(),
            );
        }
        Ok(format!("\"{raw}\""))
    }
    #[cfg(not(windows))]
    {
        Ok(format!("'{}'", raw.replace('\'', "'\\''")))
    }
}

fn spawn_bounded_pipe_reader<R: Read + Send + 'static>(
    pipe: Option<R>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let Some(mut r) = pipe else {
            return Vec::new();
        };
        let mut captured = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if captured.len() < MAX_SANDBOX_PIPE_BYTES {
                        let take = (MAX_SANDBOX_PIPE_BYTES - captured.len()).min(n);
                        captured.extend_from_slice(&buf[..take]);
                    }
                    // Continue draining remaining bytes so the child never deadlocks on a full pipe buffer.
                }
            }
        }
        captured
    })
}

const SCRUBBED_ENV_KEYS: &[&str] = &[
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GROQ_API_KEY",
    "OPENROUTER_API_KEY",
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "SUPABASE_SERVICE_ROLE_KEY",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "NPM_TOKEN",
    "CARGO_REGISTRY_TOKEN",
    "COCKPIT_REMOTE_TOKEN",
    "WHATSAPP_ACCESS_TOKEN",
    "META_ACCESS_TOKEN",
    "DEEPSEEK_API_KEY",
    "XAI_API_KEY",
    "MISTRAL_API_KEY",
    "AZURE_OPENAI_API_KEY",
    "SLACK_TOKEN",
    "DISCORD_TOKEN",
];

/// Política de aislamiento para ejecutar un comando de hook.
#[derive(Debug, Clone, Copy)]
pub struct SandboxPolicy {
    pub timeout_ms: u64,
    pub allow_network: bool,
    pub max_memory_mb: usize,
    pub max_processes: u32,
}

impl Default for SandboxPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: 15_000,
            allow_network: false,
            max_memory_mb: 512,
            max_processes: 12,
        }
    }
}

/// Resultado capturado de una ejecución en sandbox.
#[derive(Debug, Clone)]
pub struct SandboxOutput {
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub backend: &'static str,
}

impl SandboxOutput {
    pub fn success(&self) -> bool {
        !self.timed_out && self.status_code == 0
    }
}

/// Devuelve el nombre del backend de sandbox activo en este sistema operativo.
pub fn sandbox_backend_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows-job-object"
    }
    #[cfg(target_os = "macos")]
    {
        if Path::new("/usr/bin/sandbox-exec").exists() {
            "macos-seatbelt"
        } else {
            "unix-scrubbed-timeout"
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if which_in_path("bwrap") {
            "linux-bwrap"
        } else if which_in_path("firejail") {
            "linux-firejail"
        } else {
            "unix-scrubbed-timeout"
        }
    }
}

/// Indica si el backend activo aplica aislamiento real de filesystem y red (macOS Seatbelt / Linux bwrap|firejail).
pub fn sandbox_supports_fs_and_net_isolation() -> bool {
    matches!(
        sandbox_backend_name(),
        "macos-seatbelt" | "linux-bwrap" | "linux-firejail"
    )
}

/// Ejecuta un comando de shell bajo la política de sandbox del SO actual.
pub fn run_sandboxed_command(
    project_root: &Path,
    cmd_line: &str,
    extra_env: &[(&str, &str)],
    policy: SandboxPolicy,
) -> Result<SandboxOutput, String> {
    let trimmed = cmd_line.trim();
    if trimmed.is_empty() {
        return Err("Comando de hook vacío.".into());
    }
    let (mut cmd, backend) = build_sandboxed_command(project_root, trimmed, policy);
    cmd.current_dir(project_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in SCRUBBED_ENV_KEYS {
        cmd.env_remove(key);
    }
    cmd.env("COCKPIT_SANDBOX", "1");
    if !policy.allow_network
        && !matches!(backend, "macos-seatbelt" | "linux-bwrap" | "linux-firejail")
    {
        // Egress blackhole determinista cuando no hay aislamiento de red a nivel de kernel
        // (Windows o fallback Unix sin Seatbelt/bwrap/firejail).
        let discard = format!("http://{}:{}", std::net::Ipv4Addr::LOCALHOST, 9);
        cmd.env("HTTP_PROXY", &discard)
            .env("HTTPS_PROXY", &discard)
            .env("ALL_PROXY", &discard)
            .env("NO_PROXY", "127.0.0.1,localhost");
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo lanzar comando en sandbox ({backend}): {e}"))?;

    #[cfg(windows)]
    let _job_guard = attach_sandbox_job(&child, policy);

    // Drain stdout and stderr concurrently BEFORE the wait loop to prevent pipe-buffer deadlock.
    let stdout_handle = spawn_bounded_pipe_reader(child.stdout.take());
    let stderr_handle = spawn_bounded_pipe_reader(child.stderr.take());

    let deadline = Instant::now() + Duration::from_millis(policy.timeout_ms.clamp(500, 120_000));
    let mut timed_out = false;
    let mut exit_status = None;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                exit_status = Some(st);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    #[cfg(unix)]
                    kill_unix_process_group(child.id());
                    let _ = child.kill();
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("Error esperando proceso en sandbox: {e}")),
        }
    }

    let status = match exit_status {
        Some(st) => st,
        None => child
            .wait()
            .map_err(|e| format!("Error esperando fin de proceso en sandbox: {e}"))?,
    };
    let stdout_bytes = stdout_handle.join().unwrap_or_default();
    let stderr_bytes = stderr_handle.join().unwrap_or_default();
    Ok(SandboxOutput {
        status_code: status.code().unwrap_or(if timed_out { 124 } else { 1 }),
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
        timed_out,
        backend,
    })
}

fn build_sandboxed_command(
    project_root: &Path,
    cmd_line: &str,
    policy: SandboxPolicy,
) -> (Command, &'static str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = (project_root, policy);
        let mut c = Command::new("cmd");
        c.args(["/C", cmd_line]);
        c.creation_flags(0x0800_0000);
        (c, "windows-job-object")
    }
    #[cfg(target_os = "macos")]
    {
        if Path::new("/usr/bin/sandbox-exec").exists() {
            let esc = |p: &Path| {
                p.to_string_lossy()
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
            };
            let root_esc = esc(project_root);
            let root_canon = super::glob::canonicalize_for_security(project_root);
            let root_canon_esc = esc(&root_canon);
            let net_rule = if policy.allow_network {
                "(allow network*)"
            } else {
                "(deny network*)"
            };
            let mut deny_reads = Vec::new();
            if let Ok(home) = std::env::var("HOME")
                && !home.trim().is_empty()
            {
                let h = Path::new(&home);
                for rel in [".ssh", ".aws"] {
                    let p = h.join(rel);
                    deny_reads.push(format!("(subpath \"{}\")", esc(&p)));
                    let pc = super::glob::canonicalize_for_security(&p);
                    if pc != p {
                        deny_reads.push(format!("(subpath \"{}\")", esc(&pc)));
                    }
                }
            }
            let app_dir = crate::skills::app_data_dir();
            deny_reads.push(format!("(subpath \"{}\")", esc(&app_dir)));
            let app_canon = super::glob::canonicalize_for_security(&app_dir);
            if app_canon != app_dir {
                deny_reads.push(format!("(subpath \"{}\")", esc(&app_canon)));
            }
            let deny_read_rule = format!("(deny file-read* {})", deny_reads.join(" "));
            let profile = format!(
                "(version 1)(allow default){deny_read_rule}(deny file-write*)(allow file-write* (subpath \"{root_esc}\") (subpath \"{root_canon_esc}\") (subpath \"/tmp\") (subpath \"/private/tmp\")){net_rule}"
            );
            let mut c = Command::new("/usr/bin/sandbox-exec");
            c.args(["-p", &profile, "/bin/sh", "-c", cmd_line]);
            return (c, "macos-seatbelt");
        }
        let mut c = Command::new("/bin/sh");
        c.args(["-c", cmd_line]);
        (c, "unix-scrubbed-timeout")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if which_in_path("bwrap") {
            let root_str = project_root.to_string_lossy().to_string();
            let mut c = Command::new("bwrap");
            c.args([
                "--ro-bind", "/", "/",
                "--bind", &root_str, &root_str,
                "--dev", "/dev",
                "--proc", "/proc",
                "--tmpfs", "/tmp",
                "--die-with-parent",
            ]);
            if !policy.allow_network {
                c.arg("--unshare-net");
            }
            c.args(["--", "/bin/sh", "-c", cmd_line]);
            return (c, "linux-bwrap");
        }
        if which_in_path("firejail") {
            let root_str = project_root.to_string_lossy().to_string();
            let mut c = Command::new("firejail");
            c.args([
                "--quiet",
                "--noprofile",
                "--read-only=/",
                &format!("--read-write={root_str}"),
                "--read-write=/tmp",
            ]);
            if !policy.allow_network {
                c.arg("--net=none");
            }
            c.args(["--", "/bin/sh", "-c", cmd_line]);
            return (c, "linux-firejail");
        }
        let mut c = Command::new("/bin/sh");
        c.args(["-c", cmd_line]);
        (c, "unix-scrubbed-timeout")
    }
}

#[cfg(unix)]
fn kill_unix_process_group(pid: u32) {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    if pid > 0 && pid <= i32::MAX as u32 {
        unsafe {
            let _ = kill(-(pid as i32), SIGKILL);
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn which_in_path(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

#[cfg(windows)]
fn attach_sandbox_job(
    child: &std::process::Child,
    policy: SandboxPolicy,
) -> Option<std::os::windows::io::OwnedHandle> {
    use std::ffi::c_void;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimit {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        r_ops: u64,
        w_ops: u64,
        o_ops: u64,
        r_bytes: u64,
        w_bytes: u64,
        o_bytes: u64,
    }
    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimit {
        basic: BasicLimit,
        io: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const EXTENDED_INFO_CLASS: u32 = 9;
    const LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
    const LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
    const LIMIT_KILL_ON_CLOSE: u32 = 0x0000_2000;

    unsafe extern "system" {
        fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            h_job: *mut c_void,
            class: u32,
            info: *const c_void,
            len: u32,
        ) -> i32;
        fn AssignProcessToJobObject(h_job: *mut c_void, h_proc: *mut c_void) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }

    unsafe {
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut info = ExtendedLimit::default();
        info.basic.limit_flags = LIMIT_KILL_ON_CLOSE | LIMIT_ACTIVE_PROCESS | LIMIT_PROCESS_MEMORY;
        info.basic.active_process_limit = policy.max_processes.clamp(2, 64);
        info.process_memory_limit = policy.max_memory_mb.clamp(64, 4096) * 1024 * 1024;
        if SetInformationJobObject(
            job,
            EXTENDED_INFO_CLASS,
            (&info as *const ExtendedLimit).cast(),
            std::mem::size_of::<ExtendedLimit>() as u32,
        ) == 0
        {
            CloseHandle(job);
            return None;
        }
        if AssignProcessToJobObject(job, child.as_raw_handle()) == 0 {
            CloseHandle(job);
            return None;
        }
        Some(OwnedHandle::from_raw_handle(job))
    }
}
