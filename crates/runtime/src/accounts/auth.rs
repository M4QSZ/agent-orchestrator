//! Flujos de inicio/cierre de sesión OAuth cancelables en segundo plano sin consola visible
//! para Claude Code, Codex CLI, Antigravity y OpenCode / GitHub Copilot.
// cockpit-size: Shared cancelable OAuth PTY runner, provider login parsers, and clipboard helpers share tight job-state invariants.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use orchestrator_core::{AgentKind, AnsiParser};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use super::agy_auth::{
    AgyLoginPhase, agy_login_status, cancel_agy_login, logout_antigravity,
    switch_agy_google_account,
};
use super::claude::invalidate_claude_usage_probe_cache;
use super::inspect::inspect_account_and_plan;
use super::profiles::{
    apply_proxy_env_pty, clear_claude_managed_key, configure_account_command, env_for,
    run_command_output_timeout,
};

const ENGINE_LOGIN_TIMEOUT: Duration = Duration::from_secs(180);
const COPILOT_DEVICE_URL: &str = "https://github.com/login/device";
const CODEX_DEVICE_URL: &str = "https://auth.openai.com/codex/device";

const TRUSTED_OAUTH_URL_PREFIXES: &[&str] = &[
    "https://claude.ai/",
    "https://console.anthropic.com/",
    "https://anthropic.com/",
    "https://auth.openai.com/",
    "https://chatgpt.com/",
    "https://platform.openai.com/",
    "https://github.com/login/device",
    "https://accounts.google.com/",
    "https://antigravity.google/",
];

/// Fase viva del inicio de sesión en segundo plano para cualquier motor CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineLoginPhase {
    Idle,
    /// CLI iniciado, esperando abrir navegador o generar enlace/código.
    Starting,
    /// Navegador abierto esperando completar OAuth en localhost / web.
    WaitingForBrowser,
    /// El CLI mostró un código de dispositivo (`XXXX-XXXX`) o solicita pegar código.
    WaitingForCode,
    /// Código enviado; esperando confirmación del proveedor.
    ExchangingCode,
    /// Inicio de sesión completado correctamente.
    Succeeded,
    /// Inicio de sesión cancelado por el usuario.
    Cancelled,
    /// Tiempo agotado (180s) o error recuperable.
    Failed,
}

impl EngineLoginPhase {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Starting
                | Self::WaitingForBrowser
                | Self::WaitingForCode
                | Self::ExchangingCode
        )
    }
}

/// Instantánea ligera del estado de login en segundo plano para un motor concreto (0 I/O).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineLoginStatus {
    pub kind: AgentKind,
    pub generation: u64,
    pub phase: EngineLoginPhase,
    pub auth_url: Option<String>,
    pub device_code: Option<String>,
    pub message: Option<String>,
    pub error: Option<String>,
}

impl EngineLoginStatus {
    pub fn idle(kind: AgentKind) -> Self {
        Self {
            kind,
            generation: 0,
            phase: EngineLoginPhase::Idle,
            auth_url: None,
            device_code: None,
            message: None,
            error: None,
        }
    }
}

impl Default for EngineLoginStatus {
    fn default() -> Self {
        Self::idle(AgentKind::ClaudeCode)
    }
}

struct EngineLoginSession {
    cancel: mpsc::Sender<()>,
    worker: JoinHandle<()>,
}

static ENGINE_LOGIN_GEN: AtomicU64 = AtomicU64::new(0);
static ENGINE_LOGIN_SESSIONS: OnceLock<[Mutex<Option<EngineLoginSession>>; 4]> = OnceLock::new();
static ENGINE_LOGIN_STATUSES: OnceLock<[Mutex<EngineLoginStatus>; 4]> = OnceLock::new();

fn kind_slot(kind: AgentKind) -> usize {
    match kind {
        AgentKind::ClaudeCode => 0,
        AgentKind::CodexCli => 1,
        AgentKind::Antigravity => 2,
        AgentKind::OpenCode => 3,
    }
}

fn sessions_array() -> &'static [Mutex<Option<EngineLoginSession>>; 4] {
    ENGINE_LOGIN_SESSIONS.get_or_init(|| {
        [
            Mutex::new(None),
            Mutex::new(None),
            Mutex::new(None),
            Mutex::new(None),
        ]
    })
}

fn statuses_array() -> &'static [Mutex<EngineLoginStatus>; 4] {
    ENGINE_LOGIN_STATUSES.get_or_init(|| {
        [
            Mutex::new(EngineLoginStatus::idle(AgentKind::ClaudeCode)),
            Mutex::new(EngineLoginStatus::idle(AgentKind::CodexCli)),
            Mutex::new(EngineLoginStatus::idle(AgentKind::Antigravity)),
            Mutex::new(EngineLoginStatus::idle(AgentKind::OpenCode)),
        ]
    })
}

fn set_engine_status(kind: AgentKind, status: EngineLoginStatus) {
    let mut guard = statuses_array()[kind_slot(kind)]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = status;
}

fn update_engine_status_if_gen(
    kind: AgentKind,
    generation: u64,
    update: impl FnOnce(&mut EngineLoginStatus),
) {
    let mut guard = statuses_array()[kind_slot(kind)]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.generation == generation {
        update(&mut guard);
    }
}

/// Devuelve el estado en vivo del inicio de sesión en segundo plano para `kind` (sin I/O).
pub fn engine_login_status(kind: AgentKind) -> EngineLoginStatus {
    if kind == AgentKind::Antigravity {
        let agy = agy_login_status();
        let phase = match agy.phase {
            AgyLoginPhase::Idle => EngineLoginPhase::Idle,
            AgyLoginPhase::WaitingForBrowser => EngineLoginPhase::WaitingForBrowser,
            AgyLoginPhase::WaitingForCode => EngineLoginPhase::WaitingForCode,
            AgyLoginPhase::ExchangingCode => EngineLoginPhase::ExchangingCode,
            AgyLoginPhase::Succeeded => EngineLoginPhase::Succeeded,
            AgyLoginPhase::Failed => EngineLoginPhase::Failed,
        };
        return EngineLoginStatus {
            kind,
            generation: agy.generation,
            phase,
            auth_url: agy.auth_url,
            device_code: None,
            message: agy.message,
            error: agy.error,
        };
    }
    statuses_array()[kind_slot(kind)]
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn stop_engine_login_session(kind: AgentKind) {
    let old = {
        let mut guard = sessions_array()[kind_slot(kind)]
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(session) = old {
        let _ = session.cancel.send(());
        let _ = session.worker.join();
    }
}

/// Cancela cualquier inicio de sesión activo para `kind`, mata su árbol de procesos y libera estado.
pub fn cancel_engine_login(kind: AgentKind) {
    if kind == AgentKind::Antigravity {
        cancel_agy_login();
        return;
    }
    stop_engine_login_session(kind);
    let next_gen = ENGINE_LOGIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    set_engine_status(
        kind,
        EngineLoginStatus {
            kind,
            generation: next_gen,
            phase: EngineLoginPhase::Cancelled,
            auth_url: None,
            device_code: None,
            message: Some(format!(
                "Inicio de sesión de {} cancelado.",
                kind.display_name()
            )),
            error: None,
        },
    );
}

/// Limpia secuencias ANSI/CSI y extrae un código de dispositivo (`XXXX-XXXX` o `XXXX-XXXXX`).
pub fn extract_device_code(raw: &str) -> Option<String> {
    let clean = AnsiParser::strip_ansi(raw);
    for word in clean.split_whitespace() {
        let trimmed = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        let parts: Vec<&str> = trimmed.split('-').collect();
        if parts.len() == 2
            && parts[0].len() == 4
            && (4..=5).contains(&parts[1].len())
            && parts[0].chars().all(|c| c.is_ascii_alphanumeric())
            && parts[1].chars().all(|c| c.is_ascii_alphanumeric())
        {
            let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
            let all_upper = trimmed
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .all(|c| c.is_ascii_uppercase());
            if has_digit || all_upper {
                return Some(trimmed.to_ascii_uppercase());
            }
        }
    }
    None
}

fn is_url_char(c: char) -> bool {
    c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '\'' | '`' | '|')
}

fn trim_url_trailing_punct(s: &str) -> &str {
    s.trim_end_matches(['.', ',', ';', ')', ']', '}'])
}

fn looks_like_wrapped_url_continuation(token: &str) -> bool {
    if token.is_empty() || !token.chars().all(is_url_char) {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return false;
    }
    token.contains(['=', '&', '%', '_', '-', '/']) || token.len() >= 18
}

fn extract_osc8_urls(raw: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = raw;
    while let Some(start) = rest.find("\x1b]8;") {
        let after_osc = &rest[start + 4..];
        let Some(semi) = after_osc.find(';') else {
            break;
        };
        let after_params = &after_osc[semi + 1..];
        let bel = after_params.find('\x07');
        let st = after_params.find("\x1b\\");
        let end = match (bel, st) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let candidate = trim_url_trailing_punct(after_params[..end].trim());
        for prefix in TRUSTED_OAUTH_URL_PREFIXES {
            if candidate.starts_with(prefix)
                && (candidate.len() > prefix.len() || *prefix == COPILOT_DEVICE_URL)
                && candidate.chars().all(is_url_char)
            {
                urls.push(candidate.to_string());
            }
        }
        rest = &after_params[end + 1..];
    }
    urls
}

/// Extrae una URL OAuth confiable de salida PTY/ANSI (soportando OSC 8 y líneas partidas en TUI).
pub fn extract_oauth_url(raw: &str) -> Option<String> {
    let mut best: Option<String> = None;
    let mut consider = |candidate: String| {
        if best
            .as_ref()
            .is_none_or(|prev| candidate.len() > prev.len())
        {
            best = Some(candidate);
        }
    };

    for url in extract_osc8_urls(raw) {
        consider(url);
    }

    let visible = AnsiParser::strip_ansi(raw);
    for text in [visible.as_str(), raw] {
        for prefix in TRUSTED_OAUTH_URL_PREFIXES {
            for (index, _) in text.match_indices(prefix) {
                let tail = &text[index + prefix.len()..];
                let mut assembled = String::from(*prefix);
                let mut cursor = tail;
                let mut first_line = true;
                loop {
                    let end = cursor
                        .find(|c: char| !is_url_char(c) || c == '│' || c == '┃' || c == '║')
                        .unwrap_or(cursor.len());
                    let chunk = &cursor[..end];
                    if first_line {
                        assembled.push_str(chunk);
                        first_line = false;
                    } else if looks_like_wrapped_url_continuation(chunk) {
                        assembled.push_str(chunk);
                    } else {
                        break;
                    }
                    let rest = &cursor[end..];
                    let Some(nl) = rest.find('\n') else {
                        break;
                    };
                    let before_nl = &rest[..nl];
                    if !before_nl
                        .chars()
                        .all(|c| c == '\r' || c == ' ' || c == '│' || c == '┃' || c == '║')
                    {
                        break;
                    }
                    let next_line = &rest[nl + 1..];
                    let trimmed = next_line
                        .trim_start_matches(|c: char| c == ' ' || c == '│' || c == '┃' || c == '║');
                    if trimmed.is_empty() {
                        break;
                    }
                    cursor = trimmed;
                }
                let final_url = trim_url_trailing_punct(&assembled);
                if final_url.len() > prefix.len() || *prefix == COPILOT_DEVICE_URL {
                    consider(final_url.to_string());
                }
            }
        }
    }
    best
}

#[cfg(windows)]
fn set_clipboard_text_win32(text: &str) -> bool {
    use std::ffi::c_void;
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let ok = (|| -> bool {
            if EmptyClipboard().is_err() {
                return false;
            }
            let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
                return false;
            };
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                let _ = GlobalFree(Some(hmem));
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr() as *const c_void, ptr, byte_len);
            let _ = GlobalUnlock(hmem);
            if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))).is_err() {
                let _ = GlobalFree(Some(hmem));
                return false;
            }
            true
        })();
        let _ = CloseClipboard();
        ok
    }
}

fn copy_text_to_clipboard(code: &str) {
    #[cfg(windows)]
    {
        let _ = set_clipboard_text_win32(code);
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(mut child) = std::process::Command::new("pbcopy")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(code.as_bytes());
            }
            let _ = child.wait();
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for (bin, args) in [
            ("wl-copy", &[][..]),
            ("xclip", &["-selection", "clipboard"][..]),
        ] {
            if let Ok(mut child) = std::process::Command::new(bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(code.as_bytes());
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    break;
                }
            }
        }
    }
}

fn copy_code_and_open_url(code: &str, url: &str) {
    copy_text_to_clipboard(code);
    let _ = crate::browser_open::open_url(url);
}

struct EngineLoginPty {
    child: Box<dyn Child + Send + Sync>,
    pid: Option<u32>,
    output: mpsc::Receiver<Vec<u8>>,
    writer: Box<dyn Write + Send>,
    _master: Box<dyn MasterPty + Send>,
}

impl EngineLoginPty {
    fn spawn(
        kind: AgentKind,
        raw_args: &[&str],
        profile: Option<&str>,
        proxy: Option<&str>,
    ) -> Result<Self, String> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 32,
                cols: 1024,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("No se pudo abrir PTY para {}: {e}", kind.display_name()))?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        let args_vec: Vec<String> = raw_args.iter().map(|s| (*s).to_string()).collect();
        let (program, resolved_args) =
            crate::agent_runner::resolve_executable_for_pty(kind.executable_name(), &args_vec);
        let mut cmd = CommandBuilder::new(program);
        cmd.args(resolved_args);
        for key in [
            "SSH_CONNECTION",
            "SSH_CLIENT",
            "SSH_TTY",
            "REMOTE_CONTAINERS",
            "CODESPACES",
            "NO_BROWSER",
        ] {
            cmd.env_remove(key);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("NO_COLOR", "1");
        let path = std::env::var_os("PATH");
        if let Some(augmented) =
            crate::agent_runner::augment_child_path(path.as_deref(), kind.executable_name())
        {
            cmd.env("PATH", augmented);
        }
        for (k, v) in env_for(kind, profile) {
            cmd.env(k, v);
        }
        apply_proxy_env_pty(&mut cmd, kind, proxy);
        if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
            cmd.cwd(home);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Error iniciando {}: {e}", kind.display_name()))?;
        drop(pair.slave);

        let (tx, output) = mpsc::channel();
        let pty = Self {
            pid: child.process_id(),
            child,
            output,
            writer,
            _master: pair.master,
        };
        let thread_name = format!("login-pty-{}", kind.executable_name());
        thread::Builder::new()
            .name(thread_name)
            .spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("Error leyendo PTY de {}: {e}", kind.display_name()))?;
        Ok(pty)
    }

    fn send_enter(&mut self) {
        let _ = self.writer.write_all(b"\r");
        let _ = self.writer.flush();
    }

    fn read_into(&self, transcript: &mut Vec<u8>, max_wait: Duration) -> bool {
        match self.output.recv_timeout(max_wait) {
            Ok(chunk) => {
                transcript.extend(chunk);
                let excess = transcript.len().saturating_sub(64 * 1024);
                if excess > 0 {
                    transcript.drain(..excess);
                }
                true
            }
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                thread::sleep(max_wait.min(Duration::from_millis(50)));
                false
            }
        }
    }
}

impl Drop for EngineLoginPty {
    fn drop(&mut self) {
        if let Some(pid) = self.pid {
            let _ = crate::resource_guard::kill_pid_tree(pid);
            #[cfg(unix)]
            let _ = std::process::Command::new("kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn extract_error_snippet(raw: &str, fallback: &str) -> String {
    let clean = AnsiParser::strip_ansi(raw);
    clean
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| {
            !l.is_empty()
                && !l.chars().all(|c| matches!(c, '─' | '━' | '═' | '-' | '_'))
        })
        .unwrap_or(fallback)
        .to_string()
}

fn launch_cancellable_engine_login(
    kind: AgentKind,
    raw_args: &[&str],
    profile: Option<&str>,
    proxy: Option<&str>,
    device_flow: bool,
    default_device_url: Option<&'static str>,
) -> Result<String, String> {
    stop_engine_login_session(kind);
    let generation = ENGINE_LOGIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    set_engine_status(
        kind,
        EngineLoginStatus {
            kind,
            generation,
            phase: EngineLoginPhase::Starting,
            auth_url: None,
            device_code: None,
            message: Some(format!(
                "Iniciando autenticación de {}…",
                kind.display_name()
            )),
            error: None,
        },
    );

    let mut pty = match EngineLoginPty::spawn(kind, raw_args, profile, proxy) {
        Ok(p) => p,
        Err(err) => {
            set_engine_status(
                kind,
                EngineLoginStatus {
                    kind,
                    generation,
                    phase: EngineLoginPhase::Failed,
                    auth_url: None,
                    device_code: None,
                    message: None,
                    error: Some(err.clone()),
                },
            );
            return Err(err);
        }
    };

    let started = Instant::now();
    let startup_window = if device_flow {
        Duration::from_secs(15)
    } else {
        Duration::from_secs(6)
    };
    let startup_deadline = started + startup_window;
    let mut transcript = Vec::new();
    let mut sent_enter = 0u8;
    let mut auth_url: Option<String> = None;
    let mut device_code: Option<String> = None;

    while Instant::now() < startup_deadline {
        let got_chunk = pty.read_into(&mut transcript, Duration::from_millis(200));
        let raw = String::from_utf8_lossy(&transcript).into_owned();
        let plain = AnsiParser::strip_ansi(&raw);
        let lower = plain.to_ascii_lowercase();

        if let Some(url) = extract_oauth_url(&raw)
            && auth_url.as_ref().is_none_or(|prev| url.len() > prev.len())
        {
            auth_url = Some(url);
        }
        if device_code.is_none() {
            device_code = extract_device_code(&raw);
        }

        if let Ok(Some(exit)) = pty.child.try_wait() {
            if kind == AgentKind::ClaudeCode {
                invalidate_claude_usage_probe_cache(profile);
            }
            if exit.success() {
                let msg = format!(
                    "Sesión iniciada en {} (sin abrir consola).",
                    kind.display_name()
                );
                set_engine_status(
                    kind,
                    EngineLoginStatus {
                        kind,
                        generation,
                        phase: EngineLoginPhase::Succeeded,
                        auth_url: None,
                        device_code: None,
                        message: Some(msg.clone()),
                        error: None,
                    },
                );
                return Ok(msg);
            }
            let err = extract_error_snippet(
                &raw,
                &format!("Error al autenticar {}", kind.display_name()),
            );
            set_engine_status(
                kind,
                EngineLoginStatus {
                    kind,
                    generation,
                    phase: EngineLoginPhase::Failed,
                    auth_url,
                    device_code,
                    message: None,
                    error: Some(err.clone()),
                },
            );
            return Err(err);
        }

        if device_flow && kind == AgentKind::OpenCode {
            if device_code.is_some() {
                break;
            }
            if sent_enter < 2
                && (plain.contains("GitHub")
                    || plain.contains("domain")
                    || plain.contains("Enterprise"))
            {
                pty.send_enter();
                sent_enter += 1;
            } else if !got_chunk && sent_enter == 0 && started.elapsed() >= Duration::from_secs(1) {
                pty.send_enter();
                sent_enter += 1;
            }
        } else if device_flow {
            if device_code.is_some() {
                break;
            }
        } else {
            let ready_hint = auth_url.is_some()
                || device_code.is_some()
                || lower.contains("opening browser")
                || lower.contains("opening your browser")
                || lower.contains("browser")
                || lower.contains("authorize")
                || lower.contains("paste");
            if ready_hint && started.elapsed() >= Duration::from_millis(700) {
                let settle_until = Instant::now() + Duration::from_millis(300);
                while Instant::now() < settle_until {
                    let _ = pty.read_into(&mut transcript, Duration::from_millis(100));
                }
                let raw = String::from_utf8_lossy(&transcript).into_owned();
                if let Some(url) = extract_oauth_url(&raw)
                    && auth_url.as_ref().is_none_or(|prev| url.len() > prev.len())
                {
                    auth_url = Some(url);
                }
                if device_code.is_none() {
                    device_code = extract_device_code(&raw);
                }
                break;
            }
        }
    }

    if device_flow && device_code.is_none() {
        drop(pty);
        let err = format!(
            "No se pudo obtener el código de dispositivo de {} en {}s. Reintenta o verifica tu conexión.",
            kind.display_name(),
            startup_window.as_secs()
        );
        set_engine_status(
            kind,
            EngineLoginStatus {
                kind,
                generation,
                phase: EngineLoginPhase::Failed,
                auth_url,
                device_code: None,
                message: None,
                error: Some(err.clone()),
            },
        );
        return Err(err);
    }

    let resolved_url = auth_url
        .clone()
        .or_else(|| default_device_url.map(str::to_string));
    if let Some(ref code) = device_code {
        let open_target = resolved_url
            .as_deref()
            .or(default_device_url)
            .unwrap_or(COPILOT_DEVICE_URL);
        copy_code_and_open_url(code, open_target);
    }

    let initial_phase = if device_code.is_some() {
        EngineLoginPhase::WaitingForCode
    } else {
        EngineLoginPhase::WaitingForBrowser
    };
    let notice = if let Some(ref code) = device_code {
        let host = resolved_url
            .as_deref()
            .and_then(|u| u.strip_prefix("https://"))
            .unwrap_or("el navegador");
        format!(
            "Navegador abierto en {host} · Código copiado: {code}. Pégalo, autoriza y espera la confirmación (o pulsa Cancelar)."
        )
    } else {
        format!(
            "Navegador abierto para {}. Completa el acceso en la pestaña (o pulsa Cancelar).",
            kind.display_name()
        )
    };

    set_engine_status(
        kind,
        EngineLoginStatus {
            kind,
            generation,
            phase: initial_phase,
            auth_url: resolved_url.clone(),
            device_code: device_code.clone(),
            message: Some(notice.clone()),
            error: None,
        },
    );

    let (cancel_tx, cancel_rx) = mpsc::channel::<()>();
    let profile_owned = profile.map(str::to_string);
    let worker = thread::Builder::new()
        .name(format!("engine-login-{}", kind.executable_name()))
        .spawn(move || {
            run_engine_login_worker(
                pty,
                kind,
                generation,
                started,
                resolved_url,
                device_code,
                profile_owned,
                cancel_rx,
            );
        })
        .map_err(|e| format!("No se pudo monitorizar el inicio de sesión: {e}"))?;

    let mut slot = sessions_array()[kind_slot(kind)]
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *slot = Some(EngineLoginSession {
        cancel: cancel_tx,
        worker,
    });
    Ok(notice)
}

#[allow(clippy::too_many_arguments)]
fn run_engine_login_worker(
    mut pty: EngineLoginPty,
    kind: AgentKind,
    generation: u64,
    started: Instant,
    mut auth_url: Option<String>,
    mut device_code: Option<String>,
    profile: Option<String>,
    cancelled: mpsc::Receiver<()>,
) {
    let deadline = started + ENGINE_LOGIN_TIMEOUT;
    let mut transcript = Vec::new();
    let mut outcome: Option<Result<(), String>> = None;

    while Instant::now() < deadline {
        if !matches!(cancelled.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            drop(pty);
            return;
        }
        if pty.read_into(&mut transcript, Duration::from_millis(150)) {
            let raw = String::from_utf8_lossy(&transcript);
            if let Some(url) = extract_oauth_url(&raw)
                && auth_url.as_ref().is_none_or(|prev| url.len() > prev.len())
            {
                auth_url = Some(url.clone());
                update_engine_status_if_gen(kind, generation, |s| {
                    s.auth_url = Some(url);
                });
            }
            if device_code.is_none()
                && let Some(code) = extract_device_code(&raw)
            {
                device_code = Some(code.clone());
                update_engine_status_if_gen(kind, generation, |s| {
                    s.device_code = Some(code);
                    if s.phase == EngineLoginPhase::WaitingForBrowser {
                        s.phase = EngineLoginPhase::WaitingForCode;
                    }
                });
            }
        }
        if let Ok(Some(exit)) = pty.child.try_wait() {
            if exit.success() {
                outcome = Some(Ok(()));
            } else {
                let raw = String::from_utf8_lossy(&transcript);
                let err = extract_error_snippet(
                    &raw,
                    &format!("Error al autenticar {}", kind.display_name()),
                );
                outcome = Some(Err(err));
            }
            break;
        }
    }

    drop(pty);
    if !matches!(cancelled.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return;
    }
    if kind == AgentKind::ClaudeCode {
        invalidate_claude_usage_probe_cache(profile.as_deref());
    }

    match outcome {
        Some(Ok(())) => {
            update_engine_status_if_gen(kind, generation, |s| {
                s.phase = EngineLoginPhase::Succeeded;
                s.error = None;
                s.message = Some(format!(
                    "¡Sesión iniciada correctamente en {}!",
                    kind.display_name()
                ));
            });
        }
        Some(Err(err)) => {
            update_engine_status_if_gen(kind, generation, |s| {
                s.phase = EngineLoginPhase::Failed;
                s.error = Some(err);
            });
        }
        None => {
            update_engine_status_if_gen(kind, generation, |s| {
                if s.phase.is_active() {
                    s.phase = EngineLoginPhase::Failed;
                    s.error = Some(format!(
                        "Tiempo de inicio de sesión agotado (3 min) en {}. Pulsa Entrar para reintentar.",
                        kind.display_name()
                    ));
                }
            });
        }
    }
}

fn run_cli_logout_command(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<(), String> {
    let raw_args: Vec<String> = match kind {
        AgentKind::ClaudeCode => vec!["auth".into(), "logout".into()],
        AgentKind::CodexCli => vec!["logout".into()],
        _ => return Ok(()),
    };
    let (program, args) =
        crate::agent_runner::resolve_executable_for_pty(kind.executable_name(), &raw_args);
    let mut cmd = crate::bridges::hidden_console_command(&program, &args);
    configure_account_command(&mut cmd, kind, profile, proxy);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = run_command_output_timeout(&mut cmd, Duration::from_secs(15))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        Err(err.trim().to_string())
    }
}

/// Instala OpenCode y `uv` de forma silenciosa para chatear con modelos gratuitos ($0) sin cuenta.
pub fn setup_free_opencode_zero_config() -> Result<String, String> {
    let installed_now = crate::updater::ensure_engine_installed(AgentKind::OpenCode)?;
    let _ = crate::updater::ensure_uv_installed();
    if installed_now {
        Ok(
            "OpenCode instalado automáticamente. Ya puedes chatear gratis ($0) sin crear cuenta."
                .into(),
        )
    } else {
        Ok("OpenCode ya está listo. Puedes chatear gratis ($0) sin crear cuenta.".into())
    }
}

/// Ejecuta el flujo OAuth cancelable en segundo plano del CLI sin abrir consola visible.
pub fn open_login(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    open_login_with_switch(kind, profile, proxy, false)
}

/// Inicia sesión (opcionalmente cerrando sesión previa si `force_reauth == true`) en segundo plano
/// con timeout de 180s, extracción de URL/código y soporte de cancelación limpia.
pub fn open_login_with_switch(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
    force_reauth: bool,
) -> Result<String, String> {
    match kind {
        AgentKind::Antigravity => switch_agy_google_account(profile, proxy, force_reauth),
        AgentKind::OpenCode => {
            crate::updater::ensure_engine_installed(kind)?;
            launch_cancellable_engine_login(
                AgentKind::OpenCode,
                &["auth", "login", "github-copilot", "--method", "device"],
                profile,
                proxy,
                true,
                Some(COPILOT_DEVICE_URL),
            )
        }
        AgentKind::ClaudeCode => {
            let _ = crate::updater::ensure_engine_installed(kind)?;
            clear_claude_managed_key(profile);
            invalidate_claude_usage_probe_cache(profile);
            if force_reauth {
                let _ = run_cli_logout_command(kind, profile, proxy);
            }
            launch_cancellable_engine_login(
                AgentKind::ClaudeCode,
                &["auth", "login", "--claudeai"],
                profile,
                proxy,
                false,
                None,
            )
        }
        AgentKind::CodexCli => {
            let _ = crate::updater::ensure_engine_installed(kind)?;
            if force_reauth {
                let _ = run_cli_logout_command(kind, profile, proxy);
            }
            launch_cancellable_engine_login(
                AgentKind::CodexCli,
                &["login"],
                profile,
                proxy,
                false,
                None,
            )
        }
    }
}

/// Alternativa de autenticación por código de dispositivo (p. ej. `codex login --device-auth`).
pub fn open_login_device_auth(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
    force_reauth: bool,
) -> Result<String, String> {
    match kind {
        AgentKind::CodexCli => {
            let _ = crate::updater::ensure_engine_installed(kind)?;
            if force_reauth {
                let _ = run_cli_logout_command(kind, profile, proxy);
            }
            launch_cancellable_engine_login(
                AgentKind::CodexCli,
                &["login", "--device-auth"],
                profile,
                proxy,
                true,
                Some(CODEX_DEVICE_URL),
            )
        }
        AgentKind::OpenCode | AgentKind::ClaudeCode | AgentKind::Antigravity => {
            open_login_with_switch(kind, profile, proxy, force_reauth)
        }
    }
}

/// Cierra sesión de forma limpia en el CLI sin abrir consola.
pub fn logout_account(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    match kind {
        AgentKind::ClaudeCode | AgentKind::CodexCli => {
            cancel_engine_login(kind);
            if kind == AgentKind::ClaudeCode {
                clear_claude_managed_key(profile);
                invalidate_claude_usage_probe_cache(profile);
            }
            run_cli_logout_command(kind, profile, proxy)?;
            Ok(format!("Sesión cerrada en {}", kind.display_name()))
        }
        AgentKind::OpenCode => {
            cancel_engine_login(kind);
            Ok("Pulsa × en el chip del proveedor arriba para desconectarlo.".into())
        }
        AgentKind::Antigravity => logout_antigravity(profile, proxy),
    }
}

fn opencode_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("opencode"));
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| {
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("opencode")
        })
}

pub(super) fn disconnect_opencode_provider_in(
    dir: &Path,
    provider_slug: &str,
) -> Result<bool, String> {
    let mut auth_changed = false;
    let auth_path = dir.join("auth.json");
    if let Ok(raw) = std::fs::read_to_string(&auth_path)
        && let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(obj) = v.as_object_mut()
        && obj.remove(provider_slug).is_some()
    {
        let encoded = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        crate::workspace_state::atomic_write_bytes(&auth_path, encoded.as_bytes())?;
        auth_changed = true;
    }

    let mut acc_changed = false;
    let acc_path = dir.join("account.json");
    if let Ok(raw) = std::fs::read_to_string(&acc_path)
        && let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        if let Some(accounts) = v.get_mut("accounts").and_then(|a| a.as_object_mut()) {
            let keys: Vec<String> = accounts
                .iter()
                .filter_map(|(k, val)| {
                    (val.get("serviceID").and_then(|s| s.as_str()) == Some(provider_slug))
                        .then(|| k.clone())
                })
                .collect();
            for k in keys {
                accounts.remove(&k);
                acc_changed = true;
            }
        }
        if let Some(active) = v.get_mut("active").and_then(|a| a.as_object_mut())
            && active.remove(provider_slug).is_some()
        {
            acc_changed = true;
        }
        if acc_changed {
            let encoded = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            crate::workspace_state::atomic_write_bytes(&acc_path, encoded.as_bytes())?;
        }
    }
    Ok(auth_changed || acc_changed)
}

/// Desconecta un proveedor de OpenCode eliminándolo de `auth.json` y `account.json` de forma atómica,
/// respetando `XDG_DATA_HOME`.
pub fn disconnect_opencode_provider(provider_slug: &str) -> Result<bool, String> {
    let Some(dir) = opencode_data_dir() else {
        return Ok(false);
    };
    disconnect_opencode_provider_in(&dir, provider_slug)
}

/// Estado resumido legible del inicio de sesión de la cuenta (ejecutar fuera del hilo UI).
pub fn account_status(kind: AgentKind, profile: Option<&str>, proxy: Option<&str>) -> String {
    let t = inspect_account_and_plan(kind, profile, proxy);
    match (t.email, t.plan_label) {
        (Some(email), Some(plan)) => format!("{email} ({plan})"),
        (Some(email), None) => email,
        (None, Some(plan)) => format!("{} · {plan}", t.account_label),
        (None, None) => t.account_label,
    }
}

pub(super) fn parse_github_user_from_status(txt: &str) -> Option<String> {
    for line in txt.lines() {
        if let Some(idx) = line.find("account ") {
            let rest = &line[idx + "account ".len()..];
            let user: String = rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| c == '(' || c == ')')
                .to_string();
            if !user.is_empty() {
                return Some(user);
            }
        }
    }
    None
}

/// Comprueba si GitHub CLI (`gh`) tiene una cuenta autenticada (con `PATH` ampliado y timeout 8s).
pub fn inspect_github_user() -> Option<String> {
    let raw_args = ["auth", "status"].map(str::to_string);
    let (program, args) = crate::agent_runner::resolve_executable_for_pty("gh", &raw_args);
    let mut cmd = crate::bridges::hidden_console_command(&program, &args);
    let path = std::env::var_os("PATH");
    if let Some(augmented) = crate::agent_runner::augment_child_path(path.as_deref(), "gh") {
        cmd.env("PATH", augmented);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = run_command_output_timeout(&mut cmd, Duration::from_secs(8)).ok()?;
    let txt = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    parse_github_user_from_status(&txt)
}
