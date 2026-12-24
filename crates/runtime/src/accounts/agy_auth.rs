//! Flujo de autenticación Google/OAuth de Antigravity (`agy`) sin consola visible.
//!
//! Soporta automáticamente tanto el callback local (`http://localhost:<puerto>`) en 1 clic
//! como el flujo con código OOB (`https://antigravity.google/oauth-callback`), manteniendo
//! el PTY oculto vivo hasta completar o cancelar y limpiando siempre todo el árbol de procesos.

use std::io::{Read, Write};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use orchestrator_core::{AgentKind, AnsiParser};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use super::agy::{
    agy_env, agy_invocation, direct_agy_command, invalidate_agy_all_caches,
    read_agy_available_models,
};
use super::profiles::{apply_proxy_env_pty, run_command_output_timeout};

const AGY_LOGIN_NOTICE_BROWSER: &str =
    "Inicia sesión con Google en el navegador; Cockpit se conectará automáticamente.";
const AGY_LOGIN_NOTICE_CODE: &str =
    "En el navegador inicia sesión con Google y pulsa «Copiar» en el código (se pegará solo o pégalo aquí).";
const AGY_GOOGLE_URL: &str = "https://accounts.google.com/";
const AGY_ANTIGRAVITY_URL: &str = "https://antigravity.google/";

/// Fase viva del inicio de sesión Google/Antigravity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgyLoginPhase {
    Idle,
    /// Navegador abierto esperando el callback automático en `localhost`.
    WaitingForBrowser,
    /// `agy` solicitó un código de autorización OOB para pegar.
    WaitingForCode,
    /// Código enviado al PTY oculto; esperando confirmación de `agy`.
    ExchangingCode,
    /// Inicio de sesión confirmado y guardado en el llavero del sistema.
    Succeeded,
    /// Tiempo agotado o error recuperable.
    Failed,
}

impl AgyLoginPhase {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::WaitingForBrowser | Self::WaitingForCode | Self::ExchangingCode
        )
    }
}

/// Instantánea ligera del estado actual del inicio de sesión de Antigravity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgyLoginStatus {
    pub generation: u64,
    pub phase: AgyLoginPhase,
    pub auth_url: Option<String>,
    pub message: Option<String>,
    pub error: Option<String>,
}

impl Default for AgyLoginStatus {
    fn default() -> Self {
        Self {
            generation: 0,
            phase: AgyLoginPhase::Idle,
            auth_url: None,
            message: None,
            error: None,
        }
    }
}

struct AgyLoginSession {
    generation: u64,
    cancel: mpsc::Sender<()>,
    code_tx: mpsc::Sender<String>,
    worker: JoinHandle<()>,
}

static AGY_LOGIN_GEN: AtomicU64 = AtomicU64::new(0);
static AGY_LOGIN_SESSION: Mutex<Option<AgyLoginSession>> = Mutex::new(None);
static AGY_LOGIN_STATUS: OnceLock<Mutex<AgyLoginStatus>> = OnceLock::new();

fn status_lock() -> &'static Mutex<AgyLoginStatus> {
    AGY_LOGIN_STATUS.get_or_init(|| Mutex::new(AgyLoginStatus::default()))
}

fn update_status_if_gen(generation: u64, update: impl FnOnce(&mut AgyLoginStatus)) {
    let mut guard = status_lock().lock().unwrap_or_else(|e| e.into_inner());
    if guard.generation == generation {
        update(&mut guard);
    }
}

fn set_status(status: AgyLoginStatus) {
    let mut guard = status_lock().lock().unwrap_or_else(|e| e.into_inner());
    *guard = status;
}

/// Devuelve el estado en vivo del inicio de sesión de Antigravity (sin I/O).
pub fn agy_login_status() -> AgyLoginStatus {
    status_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Cancela cualquier inicio de sesión de Antigravity en curso y cierra su PTY oculto.
pub fn cancel_agy_login() {
    let mut session = AGY_LOGIN_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    stop_agy_login(&mut session);
    let next_gen = AGY_LOGIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    set_status(AgyLoginStatus {
        generation: next_gen,
        phase: AgyLoginPhase::Idle,
        auth_url: None,
        message: None,
        error: None,
    });
}

/// Permite mostrar manualmente el campo de código si el navegador mostró uno sin aviso del PTY.
pub fn request_agy_code_entry() {
    let mut guard = status_lock().lock().unwrap_or_else(|e| e.into_inner());
    if guard.phase == AgyLoginPhase::WaitingForBrowser {
        guard.phase = AgyLoginPhase::WaitingForCode;
        guard.message = Some(AGY_LOGIN_NOTICE_CODE.into());
    }
}

/// Envía el código de autorización OAuth (o la URL completa de callback) al PTY activo de `agy`.
pub fn submit_agy_login_code(raw: &str) -> Result<String, String> {
    let Some(code) = extract_agy_auth_code(raw) else {
        return Err(
            "No se encontró un código válido. Copia el código de Google en el navegador y pégalo aquí."
                .into(),
        );
    };
    let mut session_guard = AGY_LOGIN_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = session_guard.as_ref() else {
        return Err(
            "No hay un inicio de sesión de Antigravity activo. Pulsa Entrar para iniciar de nuevo."
                .into(),
        );
    };
    if session.worker.is_finished() {
        stop_agy_login(&mut session_guard);
        return Err(
            "El intento anterior ya terminó. Pulsa Entrar para abrir Google de nuevo.".into(),
        );
    }
    let generation = session.generation;
    session
        .code_tx
        .send(code)
        .map_err(|_| "La sesión de Antigravity ya se cerró. Pulsa Entrar de nuevo.".to_string())?;
    update_status_if_gen(generation, |s| {
        s.phase = AgyLoginPhase::ExchangingCode;
        s.error = None;
        s.message = Some("Verificando código con Google…".into());
    });
    Ok("Código enviado a Antigravity. Verificando cuenta de Google…".into())
}

struct AgyAuthPty {
    child: Box<dyn Child + Send + Sync>,
    pid: Option<u32>,
    output: mpsc::Receiver<Vec<u8>>,
    writer: Box<dyn Write + Send>,
    _master: Box<dyn MasterPty + Send>,
}

impl AgyAuthPty {
    fn spawn(profile: Option<&str>, proxy: Option<&str>) -> Result<Self, String> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 32,
                cols: 1024,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("No se pudo abrir la terminal de Antigravity: {e}"))?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

        let (program, args) = agy_invocation(&[]);
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args);
        // Fuerza modo escritorio local para que `agy` prefiera callback automático en localhost
        // siempre que sea posible y evita que el auto-updater bloquee el arranque.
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
        cmd.env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
        let path = std::env::var_os("PATH");
        if let Some(augmented) = crate::agent_runner::augment_child_path(path.as_deref(), "agy") {
            cmd.env("PATH", augmented);
        }
        for (key, value) in agy_env(profile, proxy) {
            cmd.env(key, value);
        }
        apply_proxy_env_pty(&mut cmd, AgentKind::Antigravity, proxy);
        if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
            cmd.cwd(home);
        }

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("No se pudo iniciar Antigravity: {e}"))?;
        drop(pair.slave);
        let (tx, output) = mpsc::channel();
        let pty = Self {
            pid: child.process_id(),
            child,
            output,
            writer,
            _master: pair.master,
        };
        thread::Builder::new()
            .name("agy-auth-output".into())
            .spawn(move || {
                let mut buf = [0; 4096];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("No se pudo leer la terminal de Antigravity: {e}"))?;
        Ok(pty)
    }

    fn send(&mut self, command: &[u8]) -> Result<(), String> {
        self.writer
            .write_all(command)
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("No se pudo enviar el comando a Antigravity: {e}"))
    }

    fn send_pasted_code(&mut self, code: &str) -> Result<(), String> {
        // Enviar el código y esperar brevemente antes de `\r` evita que los TUI (Bubble Tea)
        // descarten Enter cuando llega dentro de un mismo chunk de pegado.
        self.writer
            .write_all(code.as_bytes())
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("No se pudo enviar el código a Antigravity: {e}"))?;
        thread::sleep(Duration::from_millis(120));
        self.writer
            .write_all(b"\r")
            .and_then(|_| self.writer.flush())
            .map_err(|e| format!("No se pudo confirmar el código en Antigravity: {e}"))
    }

    fn read(&self, transcript: &mut Vec<u8>, deadline: Instant) -> bool {
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(200));
        let chunk = match self.output.recv_timeout(wait) {
            Ok(chunk) => chunk,
            Err(mpsc::RecvTimeoutError::Timeout) => return false,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                thread::sleep(wait);
                return false;
            }
        };
        transcript.extend(chunk);
        let excess = transcript.len().saturating_sub(64 * 1024);
        transcript.drain(..excess);
        true
    }
}

impl Drop for AgyAuthPty {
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

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_query_param(url: &str, name: &str) -> Option<String> {
    let (_, query_and_frag) = url.split_once('?')?;
    let query = query_and_frag.split('#').next().unwrap_or(query_and_frag);
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k.eq_ignore_ascii_case(name) {
            let decoded = percent_decode(v);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

fn is_url_char(c: char) -> bool {
    c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '\'' | '`' | '|')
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

fn trim_url_trailing_punct(s: &str) -> &str {
    s.trim_end_matches(['.', ',', ';', ')', ']', '}'])
}

fn extract_osc8_oauth_urls(raw: &str) -> Vec<String> {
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
        for prefix in [AGY_GOOGLE_URL, AGY_ANTIGRAVITY_URL] {
            if let Some(path) = candidate.strip_prefix(prefix)
                && !path.is_empty()
                && candidate.chars().all(is_url_char)
            {
                urls.push(candidate.to_string());
            }
        }
        rest = &after_params[end + 1..];
    }
    urls
}

fn extract_google_oauth_url(raw: &str) -> Option<String> {
    let mut best: Option<String> = None;
    let mut consider = |candidate: String| {
        let better = best.as_ref().is_none_or(|prev| {
            // Prioriza URLs de accounts.google.com frente a enlaces genéricos de antigravity.google
            let prev_google = prev.starts_with(AGY_GOOGLE_URL);
            let next_google = candidate.starts_with(AGY_GOOGLE_URL);
            (next_google && !prev_google)
                || (next_google == prev_google && candidate.len() > prev.len())
        });
        if better {
            best = Some(candidate);
        }
    };

    // 1. Prioriza hipervínculos OSC 8 (nunca se parten por ancho de caja TUI).
    for url in extract_osc8_oauth_urls(raw) {
        consider(url);
    }

    // 2. Escanea texto plano y recompone URLs envueltas en varias líneas/bordes de caja.
    let visible = AnsiParser::strip_ansi(raw);
    for text in [visible.as_str(), raw] {
        for prefix in [AGY_GOOGLE_URL, AGY_ANTIGRAVITY_URL] {
            for (index, _) in text.match_indices(prefix) {
                let tail = &text[index + prefix.len()..];
                let mut assembled = String::from(prefix);
                let mut cursor = tail;
                let mut first_line = true;
                loop {
                    let end = cursor
                        .find(|c: char| !is_url_char(c) || c == '│' || c == '┃' || c == '║')
                        .unwrap_or(cursor.len());
                    let chunk = &cursor[..end];
                    if first_line {
                        if chunk.is_empty() {
                            break;
                        }
                        assembled.push_str(chunk);
                        first_line = false;
                    } else if looks_like_wrapped_url_continuation(chunk) {
                        assembled.push_str(chunk);
                    } else {
                        break;
                    }
                    let rest = &cursor[end..];
                    // Solo continúa si hay salto de línea (opcionalmente tras espacios/borde de caja).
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
                if final_url.len() > prefix.len() {
                    consider(final_url.to_string());
                }
            }
        }
    }
    best
}

/// Indica si la URL OAuth usa un callback remoto/OOB (el navegador mostrará un código para copiar).
pub(crate) fn oauth_url_requires_code(url: &str) -> bool {
    let Some(redirect) = extract_query_param(url, "redirect_uri") else {
        return false;
    };
    let lower = redirect.trim().to_ascii_lowercase();
    if lower.starts_with("http://localhost")
        || lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://[::1]")
    {
        return false;
    }
    !lower.is_empty()
}

/// Extrae el código OAuth desde texto pegado manualmente o desde una URL completa de callback.
pub fn extract_agy_auth_code(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '<' | '>'));
    if trimmed.is_empty() {
        return None;
    }
    let joined: String = trimmed.lines().map(str::trim).collect();
    let candidate = if joined.starts_with("http://") || joined.starts_with("https://") {
        extract_query_param(&joined, "code")?
    } else {
        joined
    };
    let clean = candidate.trim();
    if (8..=512).contains(&clean.len())
        && clean
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '<' | '>'))
    {
        Some(clean.to_string())
    } else {
        None
    }
}

/// Detección estricta para autocaptura del portapapeles (sin falsos positivos con texto normal).
pub fn detect_clipboard_agy_auth_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let joined: String = trimmed.lines().map(str::trim).collect();
    let lower = joined.to_ascii_lowercase();
    if lower.starts_with("https://antigravity.google/")
        || crate::http_client::local_http_host(&lower).is_some()
    {
        let code = extract_query_param(&joined, "code")?;
        return ((16..=512).contains(&code.len()) && code.chars().all(|c| c.is_ascii_graphic()))
            .then_some(code);
    }
    if joined.starts_with("4/0")
        && (24..=512).contains(&joined.len())
        && joined
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | '~'))
    {
        return Some(joined);
    }
    None
}

fn agy_reports_signed_out(text: &str) -> bool {
    [
        "logged out",
        "signed out",
        "not logged in",
        "not logged into antigravity",
        "not signed in",
        "no active session",
        "logout complete",
        "logout successful",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn agy_shows_google_login(text: &str) -> bool {
    [
        "log in with google",
        "sign in with google",
        "continue with google",
        "google oauth",
        "personal google",
        "choose how to sign in",
        "sign in to antigravity",
        "log in to antigravity",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn agy_requests_auth_code(text: &str) -> bool {
    [
        "paste the authorization code",
        "paste authorization code",
        "enter the authorization code",
        "enter authorization code",
        "paste the code",
        "paste your code",
        "enter the code",
        "enter code:",
        "authorization code:",
        "verification code",
        "paste it here",
        "paste callback",
        "paste the callback",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn agy_reports_login_success(text: &str) -> bool {
    [
        "authentication successful",
        "login successful",
        "successfully logged in",
        "successfully signed in",
        "signed in as",
        "logged in as",
        "welcome to antigravity",
        "trust this workspace",
        "trust this folder",
        "what can i help",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn agy_reports_code_error(text: &str) -> bool {
    [
        "invalid code",
        "invalid_grant",
        "code expired",
        "expired code",
        "failed to exchange",
        "authentication failed",
        "login failed",
        "error exchanging",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn agy_opened_browser(text: &str) -> bool {
    [
        "opening browser",
        "opening your browser",
        "opened browser",
        "opened the browser",
        "browser has been opened",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn stop_agy_login(session: &mut Option<AgyLoginSession>) {
    if let Some(session) = session.take() {
        let _ = session.cancel.send(());
        let _ = session.worker.join();
    }
}

pub(super) fn logout_antigravity(
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    let mut session = AGY_LOGIN_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    logout_antigravity_inner(&mut session, profile, proxy)
}

fn logout_antigravity_inner(
    session: &mut Option<AgyLoginSession>,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    invalidate_agy_all_caches();
    stop_agy_login(session);
    let next_gen = AGY_LOGIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    set_status(AgyLoginStatus {
        generation: next_gen,
        phase: AgyLoginPhase::Idle,
        auth_url: None,
        message: None,
        error: None,
    });
    let mut logout_cmd = direct_agy_command(
        &[
            "-p",
            "/logout",
            "--output-format",
            "text",
            "--print-timeout",
            "12s",
        ],
        profile,
        proxy,
    );
    logout_cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let print_logged_out = run_command_output_timeout(&mut logout_cmd, Duration::from_secs(15))
        .is_ok_and(|out| {
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .to_ascii_lowercase();
            out.status.success()
                && agy_reports_signed_out(&text)
                && ![
                    "requires interactive",
                    "interactive mode only",
                    "unknown command",
                    "unknown print command",
                    "not available in print",
                    "failed to log out",
                ]
                .iter()
                .any(|marker| text.contains(marker))
        });
    let result = if print_logged_out {
        Ok(())
    } else {
        logout_agy_pty(profile, proxy)
    };
    invalidate_agy_all_caches();
    result.map(|()| {
        "Sesión cerrada en Antigravity. Pulsa Entrar para elegir otra cuenta Google.".into()
    })
}

fn logout_agy_pty(profile: Option<&str>, proxy: Option<&str>) -> Result<(), String> {
    let mut pty = AgyAuthPty::spawn(profile, proxy)?;
    let mut transcript = Vec::new();
    let ready_at = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < ready_at {
        if !pty.read(&mut transcript, ready_at) && pty.child.try_wait().ok().flatten().is_some() {
            break;
        }
    }
    let startup = AnsiParser::strip_ansi(&String::from_utf8_lossy(&transcript)).to_ascii_lowercase();
    if agy_reports_signed_out(&startup) || agy_shows_google_login(&startup) {
        return Ok(());
    }

    pty.send(b"/logout\r")?;
    transcript.clear();
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut logged_out = false;
    while Instant::now() < deadline {
        if pty.read(&mut transcript, deadline) {
            let text =
                AnsiParser::strip_ansi(&String::from_utf8_lossy(&transcript)).to_ascii_lowercase();
            if agy_reports_signed_out(&text) || agy_shows_google_login(&text) {
                logged_out = true;
                break;
            }
        } else if let Ok(Some(status)) = pty.child.try_wait() {
            logged_out = status.success();
            break;
        }
    }
    let _ = pty.send(b"/exit\r");
    if logged_out {
        Ok(())
    } else {
        Err(
            "Antigravity no confirmó el cierre de sesión. Pulsa Actualizar o vuelve a intentar."
                .into(),
        )
    }
}

fn launch_agy_google_login(
    profile: Option<&str>,
    proxy: Option<&str>,
    force_reauth: bool,
    session: &mut Option<AgyLoginSession>,
) -> Result<String, String> {
    let installed_now = crate::updater::ensure_engine_installed(AgentKind::Antigravity)?;
    let _ = crate::updater::ensure_uv_installed();
    if let Some(exe) =
        crate::bridges::stable_cockpit_mcp_exe_path().or_else(|| std::env::current_exe().ok())
    {
        let mut mcp_cmd = direct_agy_command(
            &[
                "mcp",
                "add",
                "--type",
                "stdio",
                "cockpit",
                &exe.to_string_lossy(),
                "--mcp-bridge",
                "--pc-control",
            ],
            profile,
            proxy,
        );
        mcp_cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = run_command_output_timeout(&mut mcp_cmd, Duration::from_secs(12));
    }

    let generation = AGY_LOGIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let mut pty = AgyAuthPty::spawn(profile, proxy)?;
    let started = Instant::now();
    let mut transcript = Vec::new();
    let browser_deadline = started + Duration::from_secs(25);
    let mut enters_sent = 0u8;
    let mut last_enter_at: Option<Instant> = None;
    let mut checked_already_signed_in = false;

    while Instant::now() < browser_deadline {
        let received = pty.read(&mut transcript, browser_deadline);
        let raw = String::from_utf8_lossy(&transcript).into_owned();
        let plain = AnsiParser::strip_ansi(&raw);
        let lower = plain.to_ascii_lowercase();
        let browser_opened = agy_opened_browser(&lower);
        let code_prompted = agy_requests_auth_code(&lower);
        let url = extract_google_oauth_url(&raw).filter(|url| {
            !received || (!raw.ends_with(url.as_str()) && !plain.ends_with(url.as_str()))
        });

        if browser_opened || url.is_some() || code_prompted {
            // Breve pausa de asentamiento (350 ms) para capturar el URL completo o aviso de código
            // que a menudo llega en el chunk inmediatamente posterior a "Opening browser".
            let settle_until = Instant::now() + Duration::from_millis(350);
            while Instant::now() < settle_until {
                let _ = pty.read(&mut transcript, settle_until);
            }
            let raw = String::from_utf8_lossy(&transcript).into_owned();
            let plain = AnsiParser::strip_ansi(&raw);
            let lower = plain.to_ascii_lowercase();
            let browser_opened = browser_opened || agy_opened_browser(&lower);
            let final_url = extract_google_oauth_url(&raw).or(url);
            let needs_code = code_prompted
                || agy_requests_auth_code(&lower)
                || final_url.as_deref().is_some_and(oauth_url_requires_code);

            if !browser_opened
                && let Some(ref open_target) = final_url
            {
                crate::browser_open::open_url(open_target).map_err(|e| {
                    format!("No se pudo abrir Google para conectar Antigravity: {e}")
                })?;
            }

            let initial_phase = if needs_code {
                AgyLoginPhase::WaitingForCode
            } else {
                AgyLoginPhase::WaitingForBrowser
            };
            let prefix = if installed_now {
                "Antigravity (`agy`) instalado automáticamente. "
            } else {
                ""
            };
            let notice = format!(
                "{prefix}{}",
                if needs_code {
                    AGY_LOGIN_NOTICE_CODE
                } else {
                    AGY_LOGIN_NOTICE_BROWSER
                }
            );
            set_status(AgyLoginStatus {
                generation,
                phase: initial_phase,
                auth_url: final_url.clone(),
                message: Some(notice.clone()),
                error: None,
            });

            let (cancel, cancelled) = mpsc::channel();
            let (code_tx, code_rx) = mpsc::channel::<String>();
            let worker_profile = profile.map(str::to_string);
            let worker_proxy = proxy.map(str::to_string);
            let worker = thread::Builder::new()
                .name("agy-google-login".into())
                .spawn(move || {
                    run_agy_login_worker(
                        pty,
                        generation,
                        started,
                        initial_phase,
                        final_url,
                        worker_profile,
                        worker_proxy,
                        cancelled,
                        code_rx,
                    );
                })
                .map_err(|e| format!("No se pudo mantener abierto el acceso con Google: {e}"))?;

            *session = Some(AgyLoginSession {
                generation,
                cancel,
                code_tx,
                worker,
            });
            return Ok(notice);
        }

        if !matches!(pty.child.try_wait(), Ok(None)) {
            break;
        }

        if agy_shows_google_login(&lower) {
            let can_send = match last_enter_at {
                None => started.elapsed() >= Duration::from_millis(600),
                Some(prev) => enters_sent < 2 && prev.elapsed() >= Duration::from_secs(3),
            };
            if can_send {
                pty.send(b"\r")?;
                enters_sent += 1;
                last_enter_at = Some(Instant::now());
            }
        } else if !force_reauth
            && !checked_already_signed_in
            && started.elapsed() >= Duration::from_secs(4)
            && !plain.trim().is_empty()
        {
            // Si `agy` arrancó directo al chat sin pantalla de login (p. ej. ya inició sesión
            // en Antigravity App o llavero del sistema), verifícalo y confirma en 1 clic.
            checked_already_signed_in = true;
            invalidate_agy_all_caches();
            if !read_agy_available_models(profile, proxy).is_empty() {
                let _ = pty.send(b"/exit\r");
                drop(pty);
                let msg = "¡Cuenta de Google / Antigravity ya conectada!".to_string();
                set_status(AgyLoginStatus {
                    generation,
                    phase: AgyLoginPhase::Succeeded,
                    auth_url: None,
                    message: Some(msg.clone()),
                    error: None,
                });
                return Ok(msg);
            }
        } else if enters_sent == 0
            && started.elapsed() >= Duration::from_millis(3500)
            && !plain.trim().is_empty()
        {
            // Fallback por si `agy` muestra un selector de acceso con etiqueta nueva.
            pty.send(b"\r")?;
            enters_sent += 1;
            last_enter_at = Some(Instant::now());
        }
    }

    let err =
        "Antigravity no inició el acceso con Google. Comprueba tu conexión y vuelve a intentar."
            .to_string();
    set_status(AgyLoginStatus {
        generation,
        phase: AgyLoginPhase::Failed,
        auth_url: None,
        message: None,
        error: Some(err.clone()),
    });
    Err(err)
}

#[allow(clippy::too_many_arguments)]
fn run_agy_login_worker(
    mut pty: AgyAuthPty,
    generation: u64,
    started: Instant,
    mut phase: AgyLoginPhase,
    mut auth_url: Option<String>,
    profile: Option<String>,
    proxy: Option<String>,
    cancelled: mpsc::Receiver<()>,
    code_rx: mpsc::Receiver<String>,
) {
    let deadline = started + Duration::from_secs(180);
    let mut transcript = Vec::new();
    let mut code_submitted_at: Option<Instant> = None;
    let mut last_probe_at = Instant::now();
    let mut post_code_probes = 0u8;
    let mut succeeded = false;

    while Instant::now() < deadline
        && matches!(cancelled.try_recv(), Err(mpsc::TryRecvError::Empty))
    {
        if let Ok(code) = code_rx.try_recv() {
            transcript.clear();
            match pty.send_pasted_code(&code) {
                Ok(()) => {
                    phase = AgyLoginPhase::ExchangingCode;
                    code_submitted_at = Some(Instant::now());
                    post_code_probes = 0;
                    update_status_if_gen(generation, |s| {
                        s.phase = AgyLoginPhase::ExchangingCode;
                        s.error = None;
                        s.message = Some("Verificando código con Google…".into());
                    });
                }
                Err(err) => {
                    update_status_if_gen(generation, |s| {
                        s.phase = AgyLoginPhase::Failed;
                        s.error = Some(err);
                    });
                    break;
                }
            }
        }

        if pty.read(&mut transcript, deadline) {
            let raw = String::from_utf8_lossy(&transcript);
            let plain = AnsiParser::strip_ansi(&raw);
            let lower = plain.to_ascii_lowercase();

            if let Some(better_url) = extract_google_oauth_url(&raw)
                && auth_url
                    .as_ref()
                    .is_none_or(|prev| better_url.len() > prev.len())
            {
                let url_needs_code = oauth_url_requires_code(&better_url);
                auth_url = Some(better_url.clone());
                update_status_if_gen(generation, |s| {
                    s.auth_url = Some(better_url);
                    if url_needs_code && s.phase == AgyLoginPhase::WaitingForBrowser {
                        s.phase = AgyLoginPhase::WaitingForCode;
                        s.message = Some(AGY_LOGIN_NOTICE_CODE.into());
                    }
                });
                if url_needs_code && phase == AgyLoginPhase::WaitingForBrowser {
                    phase = AgyLoginPhase::WaitingForCode;
                }
            }

            if phase == AgyLoginPhase::WaitingForBrowser && agy_requests_auth_code(&lower) {
                phase = AgyLoginPhase::WaitingForCode;
                update_status_if_gen(generation, |s| {
                    s.phase = AgyLoginPhase::WaitingForCode;
                    s.message = Some(AGY_LOGIN_NOTICE_CODE.into());
                });
            }

            if agy_reports_login_success(&lower) {
                let _ = pty.send(b"/exit\r");
                thread::sleep(Duration::from_millis(200));
                succeeded = true;
                break;
            }

            if code_submitted_at.is_some() && agy_reports_code_error(&lower) {
                code_submitted_at = None;
                phase = AgyLoginPhase::WaitingForCode;
                transcript.clear();
                update_status_if_gen(generation, |s| {
                    s.phase = AgyLoginPhase::WaitingForCode;
                    s.error = Some(
                        "El código no fue válido o expiró. Copia un código nuevo y pégalo aquí."
                            .into(),
                    );
                    s.message = Some(AGY_LOGIN_NOTICE_CODE.into());
                });
            }
        } else if !matches!(pty.child.try_wait(), Ok(None)) {
            invalidate_agy_all_caches();
            if !read_agy_available_models(profile.as_deref(), proxy.as_deref()).is_empty() {
                succeeded = true;
            }
            break;
        }

        // Verificación de respaldo ligera por si `agy` cambió su mensaje de confirmación
        // después de completar el intercambio OAuth.
        let should_probe = if let Some(sent_at) = code_submitted_at {
            post_code_probes < 3
                && sent_at.elapsed() >= Duration::from_secs(4)
                && last_probe_at.elapsed() >= Duration::from_secs(4)
        } else {
            phase == AgyLoginPhase::WaitingForBrowser
                && started.elapsed() >= Duration::from_secs(10)
                && last_probe_at.elapsed() >= Duration::from_secs(10)
        };
        if should_probe {
            last_probe_at = Instant::now();
            if code_submitted_at.is_some() {
                post_code_probes = post_code_probes.saturating_add(1);
            }
            invalidate_agy_all_caches();
            if !read_agy_available_models(profile.as_deref(), proxy.as_deref()).is_empty() {
                let _ = pty.send(b"/exit\r");
                thread::sleep(Duration::from_millis(200));
                succeeded = true;
                break;
            }
        }
    }

    drop(pty);
    invalidate_agy_all_caches();

    let was_cancelled = !matches!(cancelled.try_recv(), Err(mpsc::TryRecvError::Empty));
    if was_cancelled {
        return;
    }
    if succeeded {
        update_status_if_gen(generation, |s| {
            s.phase = AgyLoginPhase::Succeeded;
            s.error = None;
            s.message = Some("¡Cuenta de Google / Antigravity conectada!".into());
        });
    } else {
        update_status_if_gen(generation, |s| {
            if s.phase.is_active() {
                s.phase = AgyLoginPhase::Failed;
                s.error = Some(
                    "No se completó el inicio de sesión a tiempo. Pulsa Entrar para reintentar."
                        .into(),
                );
            }
        });
    }
}

pub(super) fn switch_agy_google_account(
    profile: Option<&str>,
    proxy: Option<&str>,
    force_reauth: bool,
) -> Result<String, String> {
    let mut session = AGY_LOGIN_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if force_reauth {
        logout_antigravity_inner(&mut session, profile, proxy)?;
    } else if session.as_ref().is_some_and(|s| !s.worker.is_finished()) {
        let current = agy_login_status();
        if let Some(url) = current.auth_url.as_deref() {
            let _ = crate::browser_open::open_url(url);
        }
        return Ok(current
            .message
            .unwrap_or_else(|| AGY_LOGIN_NOTICE_BROWSER.into()));
    } else {
        stop_agy_login(&mut session);
    }
    invalidate_agy_all_caches();
    let result = launch_agy_google_login(profile, proxy, force_reauth, &mut session);
    invalidate_agy_all_caches();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE_LOCAL_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth?client_id=test&redirect_uri=http%3A%2F%2Flocalhost%3A43210%2Fauth%2Fcallback&state=a%2Bb";
    const GOOGLE_OOB_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth?client_id=test&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&state=xyz";

    #[test]
    fn extracts_google_oauth_url_from_pty_output() {
        let raw = format!("\x1b[32mAuthorize at <{GOOGLE_LOCAL_URL}>.\x1b[0m\r\n");
        assert_eq!(
            extract_google_oauth_url(&raw).as_deref(),
            Some(GOOGLE_LOCAL_URL)
        );
    }

    #[test]
    fn prefers_unbroken_osc8_hyperlink_over_wrapped_visible_url() {
        let raw = format!(
            "\x1b]8;;{GOOGLE_OOB_URL}\x07https://accounts.google.com/o/oauth2/v2/auth?client_id=test\r\n&state=trunc\x1b]8;;\x07"
        );
        assert_eq!(
            extract_google_oauth_url(&raw).as_deref(),
            Some(GOOGLE_OOB_URL)
        );
    }

    #[test]
    fn unwraps_tui_box_wrapped_oauth_url() {
        let raw = "│ https://accounts.google.com/o/oauth2/v2/auth?client_id=test │\r\n│ &redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback │\r\n│ &state=xyz │\r\n│ Paste the authorization code below │";
        assert_eq!(
            extract_google_oauth_url(raw).as_deref(),
            Some(GOOGLE_OOB_URL)
        );
    }

    #[test]
    fn ignores_non_google_and_insecure_oauth_urls() {
        for text in [
            "https://accounts.google.com.example/oauth",
            "https://accounts.google.com@evil.example/oauth",
            "http://accounts.google.com/oauth",
            "https://accounts.google.com/",
        ] {
            assert_eq!(extract_google_oauth_url(text), None);
        }
    }

    #[test]
    fn detects_oob_vs_localhost_redirect_uri() {
        assert!(!oauth_url_requires_code(GOOGLE_LOCAL_URL));
        assert!(oauth_url_requires_code(GOOGLE_OOB_URL));
        assert!(!oauth_url_requires_code(
            "https://accounts.google.com/o/oauth2/v2/auth?redirect_uri=http%3A%2F%2F127.0.0.1%3A9999%2Fcb"
        ));
    }

    #[test]
    fn extracts_code_from_raw_text_or_callback_url() {
        let code = "4/0AeanS0xAbCdEfGhIjKlMnOpQrStUvWxYz123456";
        assert_eq!(extract_agy_auth_code(code).as_deref(), Some(code));
        let wrapped = "  \"4/0AeanS0xAbCdEf\nGhIjKlMnOpQrStUvWxYz123456\"  ";
        assert_eq!(extract_agy_auth_code(wrapped).as_deref(), Some(code));
        let callback_url =
            "https://antigravity.google/oauth-callback?state=s1&code=4%2F0AeanS0xAbCdEfGhIjKlMnOpQrStUvWxYz123456&scope=openid";
        assert_eq!(extract_agy_auth_code(callback_url).as_deref(), Some(code));
    }

    #[test]
    fn clipboard_auto_detect_avoids_false_positives() {
        let code = "4/0AeanS0xAbCdEfGhIjKlMnOpQrStUvWxYz123456";
        assert_eq!(detect_clipboard_agy_auth_code(code).as_deref(), Some(code));
        assert_eq!(
            detect_clipboard_agy_auth_code(
                "http://localhost:43210/auth/callback?code=4%2F0AeanS0xAbCdEfGhIjKlMnOpQrStUvWxYz123456"
            )
            .as_deref(),
            Some(code)
        );
        for non_code in [
            "hola mama como estas",
            "https://google.com/search?q=receta",
            "mi-clave-secreta-1234567890",
            "4/0short",
        ] {
            assert_eq!(detect_clipboard_agy_auth_code(non_code), None);
        }
    }
}
