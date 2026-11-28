//! Flujos de inicio/cierre de sesión OAuth sin consola visible y conexión de GitHub Copilot.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use orchestrator_core::AgentKind;

use super::agy_auth::{logout_antigravity, switch_agy_google_account};
use super::inspect::inspect_account_and_plan;
use super::profiles::{
    base_command, clear_claude_managed_key, login_line, platform_shell, shell_flag,
};

/// Limpia secuencias ANSI/CSI y extrae un código de dispositivo GitHub de 8 caracteres (`XXXX-XXXX`).
pub fn extract_device_code(raw: &str) -> Option<String> {
    let mut clean = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
            }
            continue;
        }
        clean.push(c);
    }
    for word in clean.split_whitespace() {
        let trimmed = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        let parts: Vec<&str> = trimmed.split('-').collect();
        if parts.len() == 2
            && parts[0].len() == 4
            && parts[1].len() == 4
            && parts[0].chars().all(|c| c.is_ascii_alphanumeric())
            && parts[1].chars().all(|c| c.is_ascii_alphanumeric())
        {
            return Some(trimmed.to_ascii_uppercase());
        }
    }
    None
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
                let _ = GlobalFree(hmem);
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr() as *const c_void, ptr, byte_len);
            let _ = GlobalUnlock(hmem);
            if SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0 as isize)).is_err() {
                let _ = GlobalFree(hmem);
                return false;
            }
            true
        })();
        let _ = CloseClipboard();
        ok
    }
}

fn copy_code_and_open_device_url(code: &str) {
    const DEVICE_URL: &str = "https://github.com/login/device";
    #[cfg(windows)]
    {
        let _ = set_clipboard_text_win32(code);
    }
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        if let Ok(mut child) = Command::new("pbcopy")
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
        use std::io::Write;
        for (bin, args) in [("wl-copy", &[][..]), ("xclip", &["-selection", "clipboard"][..])] {
            if let Ok(mut child) = Command::new(bin)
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
    let _ = crate::browser_open::open_url(DEVICE_URL);
}

fn connect_github_copilot_oauth(proxy: Option<&str>) -> Result<String, String> {
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    use std::io::{Read, Write};
    use std::sync::mpsc;
    use std::time::Duration;

    // OpenCode v2.3.0 `auth login` requiere una TTY interactiva; usar PTY evita abrir consola.
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: 32,
            cols: 120,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("No se pudo abrir PTY para Copilot: {e}"))?;

    let mut cmd = CommandBuilder::new(platform_shell());
    if cfg!(windows) {
        cmd.args([
            "/C",
            "opencode",
            "auth",
            "login",
            "github-copilot",
            "--method",
            "device",
        ]);
    } else {
        cmd.args(["-c", "opencode auth login github-copilot --method device"]);
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        cmd.cwd(home);
    }
    if let Some(p) = proxy {
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            cmd.env(k, p);
        }
        cmd.env("NO_PROXY", "localhost,127.0.0.1,::1");
    }

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("Error iniciando opencode auth login: {e}"))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| format!("Error leyendo PTY de Copilot: {e}"))?;
    let mut writer = pair
        .master
        .take_writer()
        .map_err(|e| format!("Error escribiendo en PTY de Copilot: {e}"))?;

    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_string());
        }
    });

    let mut sent_enter = 0u8;
    let mut acc = String::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(12);
    let mut found_code = None;
    while std::time::Instant::now() < deadline {
        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(250)) {
            acc.push_str(&chunk);
            if let Some(code) = extract_device_code(&acc) {
                found_code = Some(code);
                break;
            }
            if sent_enter < 2
                && (acc.contains("GitHub") || acc.contains("domain") || acc.contains("Enterprise"))
            {
                let _ = writer.write_all(b"\r");
                let _ = writer.flush();
                sent_enter += 1;
            }
        } else if sent_enter == 0 && std::time::Instant::now() + Duration::from_secs(11) < deadline
        {
            let _ = writer.write_all(b"\r");
            let _ = writer.flush();
            sent_enter += 1;
        }
    }

    let Some(code) = found_code else {
        let _ = child.kill();
        return Err(
            "No se pudo obtener el código de GitHub Copilot en 12s. Reintenta o verifica tu conexión."
                .into(),
        );
    };

    copy_code_and_open_device_url(&code);

    std::thread::spawn(move || {
        let _keep_master = pair.master;
        let _keep_writer = writer;
        let drain_until = std::time::Instant::now() + Duration::from_secs(180);
        while std::time::Instant::now() < drain_until {
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
            while rx.try_recv().is_ok() {}
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = child.wait();
    });

    Ok(format!(
        "Navegador abierto en github.com/login/device · Código Copilot copiado: {code}. Pégalo, autoriza y pulsa Actualizar."
    ))
}

/// Instala OpenCode y `uv` de forma silenciosa para chatear con modelos gratuitos ($0) sin cuenta.
pub fn setup_free_opencode_zero_config() -> Result<String, String> {
    let installed_now = crate::updater::ensure_engine_installed(AgentKind::OpenCode)?;
    let _ = crate::updater::ensure_uv_installed();
    if installed_now {
        Ok("OpenCode instalado automáticamente. Ya puedes chatear gratis ($0) sin crear cuenta.".into())
    } else {
        Ok("OpenCode ya está listo. Puedes chatear gratis ($0) sin crear cuenta.".into())
    }
}

/// Ejecuta el flujo OAuth del CLI sin abrir consola visible (lanza el navegador por defecto).
pub fn open_login(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
) -> Result<String, String> {
    open_login_with_switch(kind, profile, proxy, false)
}

pub fn open_login_with_switch(
    kind: AgentKind,
    profile: Option<&str>,
    proxy: Option<&str>,
    force_reauth: bool,
) -> Result<String, String> {
    match kind {
        AgentKind::ClaudeCode => {
            let _ = crate::updater::ensure_engine_installed(kind)?;
            clear_claude_managed_key(profile);
        }
        AgentKind::OpenCode => {
            let _ = crate::updater::ensure_engine_installed(kind);
            return connect_github_copilot_oauth(proxy);
        }
        AgentKind::Antigravity => {
            return switch_agy_google_account(profile, proxy, force_reauth);
        }
        AgentKind::CodexCli => {
            let _ = crate::updater::ensure_engine_installed(kind)?;
        }
    }

    let mut cmd = base_command(kind, profile, proxy);
    cmd.args([shell_flag(), login_line(kind)])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        cmd.current_dir(Path::new(&home));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let txt = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        Ok(format!(
            "Sesión iniciada en {} (sin abrir consola).",
            kind.display_name()
        ))
    } else {
        let snippet = txt
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Error al autenticar");
        Err(snippet.to_string())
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
            if kind == AgentKind::ClaudeCode {
                clear_claude_managed_key(profile);
            }
            let line = if kind == AgentKind::ClaudeCode {
                "claude auth logout"
            } else {
                "codex logout"
            };
            let mut cmd = base_command(kind, profile, proxy);
            cmd.args([shell_flag(), line])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let out = cmd.output().map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(format!("Sesión cerrada en {}", kind.display_name()))
            } else {
                let err = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                Err(err.trim().to_string())
            }
        }
        AgentKind::OpenCode => {
            Ok("Pulsa × en el chip del proveedor arriba para desconectarlo.".into())
        }
        AgentKind::Antigravity => logout_antigravity(profile, proxy),
    }
}

/// Desconecta un proveedor de OpenCode eliminándolo de `auth.json` y `account.json`.
pub fn disconnect_opencode_provider(provider_slug: &str) -> Result<bool, String> {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return Ok(false);
    };
    let dir = PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("opencode");
    let mut changed = false;

    let auth_path = dir.join("auth.json");
    if let Ok(raw) = std::fs::read_to_string(&auth_path)
        && let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(obj) = v.as_object_mut()
        && obj.remove(provider_slug).is_some()
    {
        std::fs::write(&auth_path, serde_json::to_string_pretty(&v).unwrap_or_default())
            .map_err(|e| e.to_string())?;
        changed = true;
    }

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
                changed = true;
            }
        }
        if let Some(active) = v.get_mut("active").and_then(|a| a.as_object_mut())
            && active.remove(provider_slug).is_some()
        {
            changed = true;
        }
        if changed {
            std::fs::write(&acc_path, serde_json::to_string_pretty(&v).unwrap_or_default())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(changed)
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

/// Comprueba si GitHub CLI (`gh`) tiene una cuenta autenticada (devuelve solo el usuario).
pub fn inspect_github_user() -> Option<String> {
    let mut cmd = Command::new(platform_shell());
    cmd.args([shell_flag(), "gh auth status"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    let txt = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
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
