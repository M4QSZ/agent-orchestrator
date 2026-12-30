//! Apertura multiplataforma de URLs HTTP(S) en el navegador predeterminado del sistema.

#[cfg(not(target_os = "windows"))]
use std::process::{Command, Stdio};

/// Valida que una URL sea HTTP(S) bien formada y libre de caracteres de control antes de abrirla.
pub(crate) fn validate_http_url(raw: &str) -> Result<&str, String> {
    let url = raw.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Solo se permiten URLs http:// o https://.".into());
    }
    if url.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("La URL contiene caracteres de control inválidos.".into());
    }
    Ok(url)
}

#[cfg(target_os = "windows")]
pub fn open_url(url: &str) -> Result<(), String> {
    let url = validate_http_url(url)?.to_owned();
    // Ejecutar `ShellExecuteW` en un hilo propio con COM STA (nunca en el hilo UI de GPUI):
    // 1. Evita el bug de `explorer.exe <url>` con query strings OAuth largas (`?`, `&`, `=`, `%`).
    // 2. Evita que el bucle modal Win32 (`DispatchMessageW`) dentro de `ShellExecuteW` re-entre
    //    en `window_procedure` mientras `AppCell` está prestado (abort no recuperable).
    // 3. Evita bloquear el renderizado de la UI mientras el navegador responde.
    std::thread::Builder::new()
        .name("cockpit-open-url".into())
        .spawn(move || {
            #[link(name = "ole32")]
            unsafe extern "system" {
                fn CoInitializeEx(pv_reserved: *const core::ffi::c_void, dw_co_init: u32) -> i32;
                fn CoUninitialize();
            }
            #[link(name = "shell32")]
            unsafe extern "system" {
                fn ShellExecuteW(
                    hwnd: isize,
                    lp_operation: *const u16,
                    lp_file: *const u16,
                    lp_parameters: *const u16,
                    lp_directory: *const u16,
                    n_show_cmd: i32,
                ) -> isize;
            }
            const COINIT_APARTMENTTHREADED: u32 = 0x2;
            const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
            let com_hr = unsafe {
                CoInitializeEx(
                    std::ptr::null(),
                    COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
                )
            };
            let op: Vec<u16> = "open\0".encode_utf16().collect();
            let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
            let rc = unsafe {
                ShellExecuteW(
                    0,
                    op.as_ptr(),
                    target.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1, // SW_SHOWNORMAL
                )
            };
            if com_hr >= 0 {
                unsafe { CoUninitialize() };
            }
            if rc <= 32 {
                tracing::warn!("ShellExecuteW failed to open URL (rc={rc})");
            }
        })
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir el navegador en segundo plano: {e}"))
}

#[cfg(any(target_os = "linux", test))]
fn desktop_handler_looks_like_browser(desktop_id: &str) -> bool {
    let low = desktop_id.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    const BROWSERS: &[&str] = &[
        "chrome",
        "chromium",
        "firefox",
        "brave",
        "vivaldi",
        "edge",
        "opera",
        "zen",
        "librewolf",
        "floorp",
        "waterfox",
        "epiphany",
        "falkon",
        "midori",
        "qutebrowser",
        "torbrowser",
        "browser",
        "navigator",
        "web",
    ];
    BROWSERS.iter().any(|b| low.contains(b))
}

#[cfg(target_os = "linux")]
pub fn open_url(url: &str) -> Result<(), String> {
    let url = validate_http_url(url)?;
    let spawn_detached = |bin: &str, args: &[&str]| -> bool {
        Command::new(bin)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    };

    // 1. Respetar `$BROWSER` explícito del usuario si apunta a un binario real.
    if let Ok(browser_env) = std::env::var("BROWSER") {
        let bin = browser_env.split(':').next().unwrap_or("").trim();
        if !bin.is_empty() && !bin.ends_with("xdg-open") && spawn_detached(bin, &[url]) {
            return Ok(());
        }
    }

    // 2. Comprobar que `x-scheme-handler/https` apunte a un navegador y no a un editor/gestor de archivos.
    let handler = Command::new("xdg-mime")
        .args(["query", "default", "x-scheme-handler/https"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    if desktop_handler_looks_like_browser(&handler) {
        if spawn_detached("xdg-open", &[url]) || spawn_detached("gio", &["open", url]) {
            return Ok(());
        }
    }

    // 3. Fallback directo a navegadores instalados en PATH para evitar abrir archivos/editores por error.
    for browser in [
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "brave-browser",
        "firefox",
        "zen-browser",
        "vivaldi-stable",
        "vivaldi",
        "microsoft-edge",
        "opera",
        "librewolf",
        "epiphany",
        "sensible-browser",
    ] {
        if spawn_detached(browser, &[url]) {
            return Ok(());
        }
    }

    // 4. Último recurso: delegación genérica del escritorio.
    if spawn_detached("xdg-open", &[url]) || spawn_detached("gio", &["open", url]) {
        return Ok(());
    }
    Err("No se encontró un navegador web instalado para abrir la autenticación.".into())
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn open_url(url: &str) -> Result<(), String> {
    let url = validate_http_url(url)?;
    Command::new("open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_url_validator_accepts_oauth_pkce_and_rejects_files() {
        let oauth = "https://demo.supabase.co/auth/v1/authorize?provider=google&redirect_to=http%3A%2F%2F127.0.0.1%3A54321%2Fauth%2Fcallback&code_challenge=abc_123-XYZ&code_challenge_method=S256";
        assert_eq!(validate_http_url(oauth).unwrap(), oauth);
        assert!(validate_http_url("file:///etc/passwd").is_err());
        assert!(validate_http_url("about:blank").is_err());
        assert!(validate_http_url("about:html").is_err());
        assert!(validate_http_url("C:\\Users\\test\\doc.txt").is_err());
        assert!(validate_http_url("https://example.com/\nfoo").is_err());
        assert!(desktop_handler_looks_like_browser("google-chrome.desktop"));
        assert!(desktop_handler_looks_like_browser("firefox.desktop"));
        assert!(desktop_handler_looks_like_browser("brave-browser.desktop"));
        assert!(!desktop_handler_looks_like_browser("org.gnome.Nautilus.desktop"));
        assert!(!desktop_handler_looks_like_browser("code.desktop"));
        assert!(!desktop_handler_looks_like_browser(""));
    }
}
